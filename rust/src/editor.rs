//! Alta, edición, importación y borrado de libros del catálogo.
//!
//! Reproduce las lecturas y escrituras de `frontend/src/lib/createBookApi.ts` y
//! `saveEditionVisual`. La normalización y la comparación de obras siguen en
//! JavaScript; aquí se admite una lista cerrada de columnas, la moderación la
//! decide el perfil de la sesión y RLS decide lo demás.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
    routing::{get, post, put},
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    ApiError, CatalogClient, api_error,
    library_writes::{clean_book_id, now_utc_iso},
    session::{Failure, bearer_token, current_profile, private, safe_uuid, unconfigured},
};

const BOOKS: &str = "/rest/v1/books";
const EDITIONS: &str = "/rest/v1/book_editions";
const VISUALS: &str = "/rest/v1/book_edition_visuals";
const TAXONOMY: &str = "/rest/v1/book_taxonomy";

const BOOK_SELECT: &str = "id,title,author,synopsis,cover,genre,year,pages,publisher,language,isbn,saga_name,saga_number,saga_key,hero_color,pdf_file,epub_file,provider,source_id,review_status,created_by,submitted_by_legacy_user_id,approved_by,approved_at,rejected_at,moderation_note,created_at";
const EDITION_SELECT: &str = "id,book_id,title,edition_label,binding,publisher,publication_date,year,pages,language,isbn,cover,provider,source_id,source_url,is_primary,created_at,updated_at";
const VISUAL_SELECT: &str = "edition_id,product_image_url,image_gallery,front_quad,fore_edge_quad";
const BOOK_IDENTITY: &str = "id,title,author,isbn,provider,source_id,publisher,year,pages";
const WORK_IDENTITY: &str = "id,title,author";
const EDITION_IDENTITY: &str = "id,book_id,title,edition_label,binding,publisher,year,pages,isbn,provider,source_id,is_primary";

/// Tramo que se pide, como `ROWS_PER_REQUEST`; el servidor puede dar menos.
const PAGE: &str = "1000";
const MAX_PAGES: usize = 1000;
const MAX_BYTES: usize = 4_000_000;
const MAX_URL: usize = 2048;
const MAX_TAGS: usize = 72;

const COMPARE_FAILED: &str = "No se pudo comparar el archivo con el catálogo actual.";
const FIND_FAILED: &str = "No se pudo comprobar la obra principal.";
const TAGS_FAILED: &str = "El libro se creó, pero no se pudieron guardar sus etiquetas.";
const TAGS_NOT_REPLACED: &str =
    "El libro se actualiz?, pero no se pudieron reemplazar sus etiquetas.";
const TAGS_NOT_SAVED: &str = "El libro se actualiz?, pero no se pudieron guardar sus etiquetas.";

type Reply = Result<Response, ApiError>;
type Catalog = State<Option<CatalogClient>>;
type Row = Map<String, Value>;
/// Traduce un error de PostgREST (`null` si no hubo respuesta) al mensaje propio.
type OnError = fn(&Value) -> ApiError;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
        .route("/api/editor/identities", get(identities))
        .route("/api/editor/books", post(create_book))
        .route(
            "/api/editor/books/{book_id}",
            get(find_book).put(update_book).delete(delete_book),
        )
        .route(
            "/api/editor/books/{book_id}/editions",
            get(editions).post(create_edition),
        )
        .route("/api/editor/editions/{edition_id}/visual", put(save_visual))
}

// ---------- Errores y peticiones ----------

fn failed(message: &str) -> ApiError {
    api_error(StatusCode::INTERNAL_SERVER_ERROR, message)
}

fn field<'a>(error: &'a Value, key: &str) -> &'a str {
    error.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Como `editionTableError`.
fn edition_error(error: &Value) -> ApiError {
    let message = field(error, "message").to_lowercase();
    let after = |start: &str, end: &str| {
        message
            .split_once(start)
            .is_some_and(|(_, rest)| rest.contains(end))
    };
    if matches!(field(error, "code"), "42P01" | "PGRST205")
        || message.split_once("relation ").is_some_and(|(_, rest)| {
            rest.split_once("book_editions")
                .is_some_and(|(_, tail)| tail.contains(" does not exist"))
        })
        || after("could not find ", "book_editions")
    {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Falta activar el sistema de ediciones en Supabase. Ejecuta primero supabase/book-editions.sql.",
        );
    }
    failed("No se pudieron consultar las ediciones.")
}

fn visual_error(error: &Value) -> ApiError {
    if matches!(field(error, "code"), "42P01" | "PGRST205")
        && field(error, "message")
            .to_lowercase()
            .contains("book_edition_visuals")
    {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Falta activar las texturas 3D en Supabase (book-edition-visuals-v1).",
        );
    }
    failed("No se pudieron guardar las texturas de esta edición.")
}

/// Petición en nombre de la sesión (o como visitante) que devuelve filas.
async fn rows(
    catalog: &CatalogClient,
    token: Option<&str>,
    method: Method,
    path: &str,
    query: &[(&str, String)],
    body: Option<&Value>,
    on_error: OnError,
) -> Result<Vec<Value>, ApiError> {
    let lost = || on_error(&Value::Null);
    // Solo las texturas son un upsert: un alta nunca puede pisar otra fila.
    let prefer = match path {
        VISUALS => "return=representation,resolution=merge-duplicates",
        _ => "return=representation",
    };
    let mut request = catalog
        .client
        .request(method, format!("{}{path}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .header("prefer", prefer)
        .query(query);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(body) = body {
        request = request.json(body);
    }
    let mut response = request.send().await.map_err(|_| lost())?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(Failure::Unauthorized.into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| lost())? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(lost());
        }
        bytes.extend_from_slice(&chunk);
    }
    if !status.is_success() {
        return Err(on_error(
            &serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        ));
    }
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_slice(&bytes).map_err(|_| lost())
}

/// Filtro por un único identificador ya validado.
fn eq(column: &'static str, id: &str) -> (&'static str, String) {
    (column, format!("eq.{id}"))
}

fn book_id(raw: &str) -> Result<String, Failure> {
    clean_book_id(raw).map_err(|_| Failure::Invalid("El libro no es válido."))
}

fn client(catalog: Option<CatalogClient>) -> Result<CatalogClient, ApiError> {
    catalog.ok_or_else(unconfigured)
}

fn session(headers: &HeaderMap) -> Result<&str, Failure> {
    bearer_token(headers).ok_or(Failure::Unauthorized)
}

struct Profile {
    id: String,
    legacy_id: Value,
    admin: bool,
}

async fn profile(catalog: &CatalogClient, token: &str) -> Result<Profile, ApiError> {
    let broken = || failed("No se pudo comprobar tu perfil.");
    let row = match current_profile(catalog, token).await {
        Ok(row) => row.ok_or_else(broken)?,
        Err(Failure::Unauthorized) => return Err(Failure::Unauthorized.into()),
        Err(_) => return Err(broken()),
    };
    Ok(Profile {
        id: field(&row, "id").to_owned(),
        legacy_id: row.get("legacy_id").cloned().unwrap_or(Value::Null),
        admin: row.get("is_admin").and_then(Value::as_bool) == Some(true),
    })
}

async fn admin(
    catalog: &CatalogClient,
    token: &str,
    message: &'static str,
) -> Result<(), ApiError> {
    if !profile(catalog, token).await?.admin {
        return Err(Failure::Forbidden(message).into());
    }
    Ok(())
}

// ---------- Validación de la entrada ----------

#[derive(Clone, Copy)]
enum Kind {
    Text(usize),
    Int,
    Url,
}

use Kind::{Int, Text, Url};

const BOOK_COLUMNS: &[(&str, Kind)] = &[
    ("title", Text(1000)),
    ("author", Text(1000)),
    ("synopsis", Text(20_000)),
    ("cover", Url),
    ("genre", Text(5000)),
    ("year", Int),
    ("pages", Int),
    ("publisher", Text(500)),
    ("language", Text(100)),
    ("isbn", Text(64)),
    ("saga_name", Text(500)),
    ("saga_number", Int),
    ("saga_key", Text(500)),
    ("hero_color", Text(64)),
    ("pdf_file", Url),
    ("epub_file", Url),
    ("provider", Text(100)),
    ("source_id", Text(500)),
];

const EDITION_COLUMNS: &[(&str, Kind)] = &[
    ("title", Text(1000)),
    ("edition_label", Text(500)),
    ("binding", Text(500)),
    ("publisher", Text(500)),
    ("publication_date", Text(100)),
    ("year", Text(32)),
    ("pages", Int),
    ("language", Text(100)),
    ("isbn", Text(64)),
    ("cover", Url),
    ("provider", Text(100)),
    ("source_id", Text(500)),
    ("source_url", Url),
];

const BAD_DATA: Failure = Failure::Invalid("Los datos del libro no son válidos.");

/// Ruta relativa o `http(s)`; nunca `javascript:`, `data:` ni `//otro-host`.
fn safe_url(value: &str) -> bool {
    if value.len() > MAX_URL
        || value.chars().any(char::is_control)
        || value.trim_start() != value
        || value.starts_with("//")
        || value.starts_with('\\')
    {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    let has_scheme = lower.split_once(':').is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
    });
    !has_scheme || lower.starts_with("https://") || lower.starts_with("http://")
}

/// Copia solo las columnas admitidas; el resto de claves se descarta.
fn pick(value: &Value, columns: &[(&str, Kind)]) -> Result<Row, Failure> {
    let source = value.as_object().ok_or(BAD_DATA)?;
    let mut row = Row::new();
    for (name, kind) in columns {
        let Some(value) = source.get(*name) else {
            continue;
        };
        let valid = match (kind, value) {
            (_, Value::Null) => true,
            (Text(max), Value::String(text)) => text.chars().count() <= *max,
            (Url, Value::String(text)) => safe_url(text),
            (Int, Value::Number(n)) => n.as_i64().is_some_and(|n| i32::try_from(n).is_ok()),
            _ => false,
        };
        if !valid {
            return Err(match kind {
                Url => Failure::Invalid("Hay una dirección de imagen o archivo no válida."),
                Text(_) if value.is_string() => Failure::Invalid("Hay un texto demasiado largo."),
                _ => BAD_DATA,
            });
        }
        row.insert((*name).to_owned(), value.clone());
    }
    Ok(row)
}

/// Columnas de un libro; `buildBookPayload` siempre trae título y autoría.
fn book_row(value: &Value) -> Result<Row, Failure> {
    let row = pick(value, BOOK_COLUMNS)?;
    for (key, message) in [
        ("title", "Escribe el título del libro."),
        ("author", "Escribe el autor del libro."),
    ] {
        if row
            .get(key)
            .and_then(Value::as_str)
            .is_none_or(|text| text.trim().is_empty())
        {
            return Err(Failure::Invalid(message));
        }
    }
    Ok(row)
}

fn image(value: &Value) -> bool {
    value.as_str().is_some_and(|url| {
        url.starts_with("https://")
            && url.len() <= MAX_URL
            && !url.chars().any(|c| c.is_control() || c.is_whitespace())
    })
}

fn quad(value: &Value) -> bool {
    let unit = |n: &Value| n.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n));
    value.is_null()
        || value.as_array().is_some_and(|points| {
            points.len() == 4
                && points.iter().all(|point| {
                    point
                        .as_array()
                        .is_some_and(|p| p.len() == 2 && p.iter().all(unit))
                })
        })
}

/// Textura ya normalizada por `normalizeBookVisual`; `None` si no hay foto.
fn visual_row(value: Option<&Value>) -> Result<Option<Row>, Failure> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let invalid = Failure::Invalid("Elige una foto de producto HTTPS válida.");
    let url = &value["product_image_url"];
    let gallery = match &value["image_gallery"] {
        Value::Null => json!([]),
        gallery => gallery.clone(),
    };
    let (front, edge) = (&value["front_quad"], &value["fore_edge_quad"]);
    let gallery_ok = gallery
        .as_array()
        .is_some_and(|list| list.len() <= 8 && list.iter().all(image));
    if !image(url) || !gallery_ok {
        return Err(invalid);
    }
    if !quad(front) || !quad(edge) {
        return Err(Failure::Invalid(
            "Revisa las cuatro esquinas: la selección no puede cruzarse ni quedar vacía.",
        ));
    }
    let mut row = Row::new();
    row.insert("product_image_url".into(), url.clone());
    row.insert("image_gallery".into(), gallery);
    row.insert("front_quad".into(), front.clone());
    row.insert("fore_edge_quad".into(), edge.clone());
    Ok(Some(row))
}

fn taxonomy_rows(value: &Value, book_id: &str) -> Result<Vec<Value>, Failure> {
    let list = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Array(list) if list.len() <= MAX_TAGS => list,
        _ => return Err(Failure::Invalid("Las etiquetas no son válidas.")),
    };
    list.iter()
        .map(|item| {
            let kind = field(item, "kind");
            let value = field(item, "value");
            let position = item["position"].as_u64().filter(|n| *n < MAX_TAGS as u64);
            match position {
                Some(position)
                    if ["theme", "aesthetic", "audience"].contains(&kind)
                        && !value.is_empty()
                        && value.chars().count() <= 500 =>
                {
                    Ok(json!({"book_id": book_id, "kind": kind, "value": value, "position": position}))
                }
                _ => Err(Failure::Invalid("Las etiquetas no son válidas.")),
            }
        })
        .collect()
}

// ---------- Lecturas ----------

#[derive(Deserialize)]
pub struct IdentitiesQuery {
    #[serde(default)]
    only: String,
}

/// Tabla entera por tramos de `id`, como `fetchAllRows`. Cada fila va como
/// lista de valores para no rebasar el tamaño de respuesta de la función.
async fn all_rows(
    catalog: &CatalogClient,
    token: &str,
    path: &str,
    columns: &str,
    on_error: OnError,
) -> Result<Value, ApiError> {
    let names: Vec<&str> = columns.split(',').collect();
    let mut all = Vec::new();
    let mut last: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut query = vec![
            ("select", columns.to_owned()),
            ("order", "id.asc".to_owned()),
            ("limit", PAGE.to_owned()),
        ];
        if let Some(last) = &last {
            query.push(("id", format!("gt.{last}")));
        }
        let page = rows(
            catalog,
            Some(token),
            Method::GET,
            path,
            &query,
            None,
            on_error,
        )
        .await?;
        // Se para en el tramo vacío, no en el corto.
        let Some(end) = page.last() else {
            return Ok(json!({"columns": names, "rows": all}));
        };
        let next = field(end, "id").to_owned();
        if next.is_empty() || last.as_ref() == Some(&next) {
            break;
        }
        last = Some(next);
        all.extend(
            page.into_iter()
                .map(|mut row| Value::Array(names.iter().map(|name| row[*name].take()).collect())),
        );
    }
    // Un catálogo a medias daría por nuevos libros que ya existen.
    Err(on_error(&Value::Null))
}

/// `GET /api/editor/identities[?only=books]`.
pub async fn identities(
    State(catalog): Catalog,
    Query(query): Query<IdentitiesQuery>,
    headers: HeaderMap,
) -> Reply {
    let catalog = client(catalog)?;
    let token = session(&headers)?;
    if query.only == "books" {
        let books = all_rows(&catalog, token, BOOKS, WORK_IDENTITY, |_| {
            failed(FIND_FAILED)
        })
        .await?;
        return Ok(private(json!({"ok": true, "books": books})));
    }
    let (books, editions) = tokio::join!(
        all_rows(&catalog, token, BOOKS, BOOK_IDENTITY, |_| failed(
            COMPARE_FAILED
        )),
        all_rows(&catalog, token, EDITIONS, EDITION_IDENTITY, edition_error),
    );
    Ok(private(
        json!({"ok": true, "books": books?, "editions": editions?}),
    ))
}

async fn one_book(
    catalog: &CatalogClient,
    token: &str,
    id: &str,
    select: &str,
    on_error: OnError,
) -> Result<Option<Value>, ApiError> {
    let query = [("select", select.to_owned()), eq("id", id)];
    let found = rows(
        catalog,
        Some(token),
        Method::GET,
        BOOKS,
        &query,
        None,
        on_error,
    )
    .await?;
    Ok(found.into_iter().next())
}

/// `GET /api/editor/books/{id}`: `book: null` si no está.
pub async fn find_book(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = client(catalog)?;
    let token = session(&headers)?;
    let id = book_id(&id)?;
    let book = one_book(&catalog, token, &id, BOOK_SELECT, |_| failed(FIND_FAILED)).await?;
    Ok(private(json!({"ok": true, "book": book})))
}

/// `GET /api/editor/books/{id}/editions`: también sin sesión.
pub async fn editions(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = client(catalog)?;
    let token = match headers.contains_key(header::AUTHORIZATION) {
        true => Some(session(&headers)?),
        false => None,
    };
    let query = [
        ("select", EDITION_SELECT.to_owned()),
        eq("book_id", &book_id(&id)?),
        (
            "order",
            "is_primary.desc,year.desc.nullslast,created_at.asc".to_owned(),
        ),
    ];
    let found = rows(
        &catalog,
        token,
        Method::GET,
        EDITIONS,
        &query,
        None,
        edition_error,
    )
    .await?;
    Ok(private(json!({"ok": true, "editions": found})))
}

// ---------- Escrituras ----------

async fn upsert_visual(
    catalog: &CatalogClient,
    token: &str,
    edition_id: &str,
    mut visual: Row,
) -> Result<Value, ApiError> {
    visual.insert("edition_id".into(), json!(edition_id));
    visual.insert("updated_at".into(), json!(now_utc_iso()));
    let query = [
        ("on_conflict", "edition_id".to_owned()),
        ("select", VISUAL_SELECT.to_owned()),
    ];
    let body = Value::Object(visual);
    rows(
        catalog,
        Some(token),
        Method::POST,
        VISUALS,
        &query,
        Some(&body),
        visual_error,
    )
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| visual_error(&Value::Null))
}

/// Como `insertEdition`: inserta y, si la textura falla, borra solo esa edición.
async fn insert_edition(
    catalog: &CatalogClient,
    token: &str,
    book_id: &str,
    mut row: Row,
    primary: bool,
    visual: Option<Row>,
) -> Result<Value, ApiError> {
    row.insert("book_id".into(), json!(book_id));
    row.insert("is_primary".into(), json!(primary));
    let query = [("select", EDITION_SELECT.to_owned())];
    let body = Value::Object(row);
    let edition = rows(
        catalog,
        Some(token),
        Method::POST,
        EDITIONS,
        &query,
        Some(&body),
        edition_error,
    )
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| edition_error(&Value::Null))?;
    if let Some(visual) = visual {
        let id = field(&edition, "id");
        if !safe_uuid(id) {
            return Err(visual_error(&Value::Null));
        }
        if let Err(error) = upsert_visual(catalog, token, id, visual).await {
            // Solo se deshace la edición creada en esta operación.
            let filter = [eq("id", id), eq("book_id", book_id)];
            let _ = rows(
                catalog,
                Some(token),
                Method::DELETE,
                EDITIONS,
                &filter,
                None,
                edition_error,
            )
            .await;
            return Err(error);
        }
    }
    Ok(edition)
}

async fn insert_taxonomy(
    catalog: &CatalogClient,
    token: &str,
    tags: Vec<Value>,
    on_error: OnError,
) -> Result<(), ApiError> {
    if tags.is_empty() {
        return Ok(());
    }
    let body = Value::Array(tags);
    rows(
        catalog,
        Some(token),
        Method::POST,
        TAXONOMY,
        &[],
        Some(&body),
        on_error,
    )
    .await?;
    Ok(())
}

/// `POST /api/editor/books`: obra, edición principal, textura y etiquetas.
pub async fn create_book(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = client(catalog)?;
    let token = session(&headers)?;
    let id = book_id(field(&body["book"], "id"))?;
    let mut book = book_row(&body["book"])?;
    let edition = pick(&body["edition"], EDITION_COLUMNS)?;
    let visual = visual_row(body.get("visual"))?;
    let tags = taxonomy_rows(&body["taxonomy"], &id)?;

    let person = profile(&catalog, token).await?;
    let approved = |value: Value| if person.admin { value } else { Value::Null };
    for file in ["pdf_file", "epub_file"] {
        let value = book.remove(file).unwrap_or(Value::Null);
        book.insert(file.into(), approved(value));
    }
    let status = if person.admin { "approved" } else { "pending" };
    for (key, value) in [
        ("id", json!(id)),
        ("review_status", json!(status)),
        ("created_by", json!(person.id)),
        ("submitted_by_legacy_user_id", person.legacy_id.clone()),
        ("approved_by", approved(json!(person.id))),
        ("approved_at", approved(json!(now_utc_iso()))),
        ("rejected_at", Value::Null),
        ("moderation_note", Value::Null),
    ] {
        book.insert(key.into(), value);
    }

    let broken: OnError = |_| failed("No se pudo crear el libro.");
    let query = [("select", BOOK_SELECT.to_owned())];
    let row = Value::Object(book);
    let created = rows(
        &catalog,
        Some(token),
        Method::POST,
        BOOKS,
        &query,
        Some(&row),
        broken,
    )
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| broken(&Value::Null))?;

    let saved = async {
        insert_edition(&catalog, token, &id, edition, true, visual).await?;
        insert_taxonomy(&catalog, token, tags, |_| failed(TAGS_FAILED)).await
    }
    .await;
    if let Err(error) = saved {
        // Solo el libro recién creado y propio; se devuelve el error original.
        let filter = [eq("id", &id), eq("created_by", &person.id)];
        let _ = rows(
            &catalog,
            Some(token),
            Method::DELETE,
            BOOKS,
            &filter,
            None,
            broken,
        )
        .await;
        return Err(error);
    }
    Ok(private(json!({"ok": true, "book": created})))
}

/// `POST /api/editor/books/{id}/editions`: otra edición, solo administradoras.
pub async fn create_edition(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = client(catalog)?;
    let token = session(&headers)?;
    let id = book_id(&id)?;
    let edition = pick(&body["edition"], EDITION_COLUMNS)?;
    let visual = visual_row(body.get("visual"))?;
    admin(
        &catalog,
        token,
        "Solo una administradora puede añadir ediciones.",
    )
    .await?;
    let edition = insert_edition(&catalog, token, &id, edition, false, visual).await?;
    Ok(private(json!({"ok": true, "edition": edition})))
}

/// Equivale a `normalizedIdentity` para alfabetos latinos.
fn identity(value: &str) -> String {
    const ACCENTS: [(char, &str); 17] = [
        ('a', "àáâãäåāăą"),
        ('c', "çćĉċč"),
        ('d', "ď"),
        ('e', "èéêëēĕėęě"),
        ('g', "ĝğġģ"),
        ('h', "ĥ"),
        ('i', "ìíîïĩīĭį"),
        ('j', "ĵ"),
        ('k', "ķ"),
        ('l', "ĺļľ"),
        ('n', "ñńņň"),
        ('o', "òóôõöōŏő"),
        ('r', "ŕŗř"),
        ('s', "śŝşšș"),
        ('t', "ţťț"),
        ('u', "ùúûüũūŭůűų"),
        ('y', "ýÿŷ"),
    ];
    let plain: String = value
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| {
            if matches!(c, 'ź' | 'ż' | 'ž') {
                return 'z';
            }
            if c == 'ŵ' {
                return 'w';
            }
            let c = ACCENTS
                .iter()
                .find(|(_, set)| set.contains(c))
                .map_or(c, |(base, _)| *base);
            if c.is_ascii_alphanumeric() { c } else { ' ' }
        })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Campos de la edición principal que salen del libro ya guardado.
fn from_saved_book(edition: &mut Row, book: &Value) {
    for key in [
        "title",
        "publisher",
        "year",
        "pages",
        "language",
        "isbn",
        "cover",
        "provider",
        "source_id",
    ] {
        let value = match &book[key] {
            Value::String(text) if key == "isbn" => {
                let isbn: String = text
                    .to_uppercase()
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == 'X')
                    .collect();
                Some(isbn)
                    .filter(|isbn| !isbn.is_empty())
                    .map_or(Value::Null, Value::String)
            }
            Value::String(text) if !text.trim().is_empty() => json!(text.trim()),
            Value::Number(n) if key == "year" => json!(n.to_string()),
            Value::Number(n) => json!(n),
            _ => match key {
                "title" => json!(""),
                "language" => json!("es"),
                "source_id" => edition.get(key).cloned().unwrap_or(Value::Null),
                _ => Value::Null,
            },
        };
        edition.insert(key.into(), value);
    }
}

/// Como `syncPrimaryEdition`: conserva lo propio de la edición principal.
async fn sync_primary(
    catalog: &CatalogClient,
    token: &str,
    book_id: &str,
    mut payload: Row,
    visual: Option<Row>,
    previous_title: &str,
) -> Result<(), ApiError> {
    let query = [
        ("select", EDITION_SELECT.to_owned()),
        eq("book_id", book_id),
        ("is_primary", "eq.true".to_owned()),
    ];
    let found = rows(
        catalog,
        Some(token),
        Method::GET,
        EDITIONS,
        &query,
        None,
        edition_error,
    )
    .await?;
    if found.len() > 1 {
        return Err(edition_error(&Value::Null));
    }
    let Some(primary) = found.first() else {
        insert_edition(catalog, token, book_id, payload, true, visual).await?;
        return Ok(());
    };
    let id = field(primary, "id");
    if !safe_uuid(id) {
        return Err(edition_error(&Value::Null));
    }
    let used_work_title =
        !previous_title.is_empty() && identity(field(primary, "title")) == identity(previous_title);
    for key in [
        "title",
        "edition_label",
        "binding",
        "publication_date",
        "source_url",
    ] {
        if (key != "title" || !used_work_title) && !field(primary, key).is_empty() {
            payload.insert(key.into(), primary[key].clone());
        }
    }
    payload.insert("book_id".into(), json!(book_id));
    payload.insert("is_primary".into(), json!(true));
    let body = Value::Object(payload);
    rows(
        catalog,
        Some(token),
        Method::PATCH,
        EDITIONS,
        &[eq("id", id)],
        Some(&body),
        edition_error,
    )
    .await?;
    Ok(())
}

/// `PUT /api/editor/books/{id}`: solo administradoras.
pub async fn update_book(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = client(catalog)?;
    let token = session(&headers)?;
    let id = book_id(&id)?;
    let patch = Value::Object(book_row(&body["patch"])?);
    let mut edition = pick(&body["edition"], EDITION_COLUMNS)?;
    let visual = visual_row(body.get("visual"))?;
    let tags = taxonomy_rows(&body["taxonomy"], &id)?;
    admin(
        &catalog,
        token,
        "Solo una administradora puede editar libros.",
    )
    .await?;

    let existing = one_book(&catalog, token, &id, "id,title", |_| {
        failed("No se pudo cargar el libro para editarlo.")
    })
    .await?
    .ok_or(Failure::NotFound("No encontramos ese libro."))?;

    let broken: OnError = |_| failed("No se pudo actualizar el libro.");
    let query = [("select", BOOK_SELECT.to_owned()), eq("id", &id)];
    let book = rows(
        &catalog,
        Some(token),
        Method::PATCH,
        BOOKS,
        &query,
        Some(&patch),
        broken,
    )
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| broken(&Value::Null))?;

    from_saved_book(&mut edition, &book);
    sync_primary(
        &catalog,
        token,
        &id,
        edition,
        visual,
        field(&existing, "title"),
    )
    .await?;
    rows(
        &catalog,
        Some(token),
        Method::DELETE,
        TAXONOMY,
        &[eq("book_id", &id)],
        None,
        |_| failed(TAGS_NOT_REPLACED),
    )
    .await?;
    insert_taxonomy(&catalog, token, tags, |_| failed(TAGS_NOT_SAVED)).await?;
    Ok(private(json!({"ok": true, "book": book})))
}

/// `DELETE /api/editor/books/{id}`: solo administradoras, un único libro.
pub async fn delete_book(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = client(catalog)?;
    let token = session(&headers)?;
    let id = book_id(&id)?;
    admin(
        &catalog,
        token,
        "Solo una administradora puede eliminar libros.",
    )
    .await?;
    one_book(&catalog, token, &id, "id,title", |_| {
        failed("No se pudo comprobar el libro antes de eliminarlo.")
    })
    .await?
    .ok_or(Failure::NotFound("No encontramos ese libro."))?;
    rows(
        &catalog,
        Some(token),
        Method::DELETE,
        BOOKS,
        &[eq("id", &id)],
        None,
        |_| failed("No se pudo eliminar el libro."),
    )
    .await?;
    Ok(private(json!({"ok": true, "deleted": true, "id": id})))
}

/// `PUT /api/editor/editions/{id}/visual`: RLS solo deja a administradoras.
pub async fn save_visual(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = client(catalog)?;
    let token = session(&headers)?;
    if !safe_uuid(&id) {
        return Err(Failure::Invalid("La edición no es válida.").into());
    }
    let visual = visual_row(body.get("visual"))?
        .ok_or(Failure::Invalid("Elige una foto de producto HTTPS válida."))?;
    admin(
        &catalog,
        token,
        "Solo una administradora puede guardar las texturas.",
    )
    .await?;
    let saved = upsert_visual(&catalog, token, &id, visual).await?;
    Ok(private(json!({"ok": true, "visual": saved})))
}
