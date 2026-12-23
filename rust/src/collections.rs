//! Colecciones públicas y colecciones de la biblioteca.
//!
//! Reproduce `frontend/src/lib/collectionsApi.js` y `libraryCollections.js`.
//! Todo va con el token de la sesión (o como visitante en las lecturas que ya
//! eran públicas), así que RLS decide qué se ve y qué se puede cambiar.

use std::collections::{HashMap, HashSet};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post, put},
};
use reqwest::Method;
use serde_json::{Value, json};

use crate::{
    ApiError, CatalogClient, api_error,
    club_writes::user_id,
    library_writes::now_utc_iso,
    session::{Failure, bearer_token, current_profile, private, safe_uuid, unconfigured},
};

const MAX_BYTES: usize = 4_000_000;
const MAX_BOOK_ID: usize = 200;
/// Tope de entrada; el límite real (80/280) lo aplica la base de datos.
const MAX_READER_TEXT: usize = 1000;
const FIELDS: &str = "id,creator_id,title,description,is_curated,created_at,updated_at";
const BOOK_FIELDS: &str = "id,title,author,cover,genre,year,synopsis,saga_name,saga_number";
const LIBRARY_FIELDS: &str =
    "id,owner_id,name,description,accent_color,visibility,created_at,updated_at";
const LIBRARY_BOOK_FIELDS: &str =
    "collection_id,book_id,sort_order,added_at,books(id,title,author,cover)";

const COLLECTIONS: &str = "reader_collections";
const BOOKS: &str = "reader_collection_books";
const LIKES: &str = "reader_collection_likes";
const LIBRARY: &str = "library_collections";
const LIBRARY_BOOKS: &str = "library_collection_books";
const FOLLOWS: &str = "library_collection_follows";

const ACCENTS: [&str; 8] = [
    "#b8896a", "#c97d60", "#9c7658", "#7f8f74", "#8798a5", "#a88ba8", "#c3a668", "#8f6b62",
];
/// `raise exception` de `set_library_collection_books` que la web ya mostraba.
const BOOK_ERRORS: [&str; 4] = [
    "authentication required",
    "collection book limit exceeded",
    "collection not found",
    "book is not in owner library",
];

const LOAD_ERROR: &str = "No se pudieron cargar las colecciones.";
const LIKE_ERROR: &str = "No se pudo actualizar el me gusta.";
const CREATE_ERROR: &str = "No se pudo crear la colección.";
const BOOKS_ERROR: &str = "No se pudieron añadir los libros.";
const SAVE_ERROR: &str = "No se pudo guardar la colección.";
const DELETE_ERROR: &str = "No se pudo eliminar la colección.";
const FOLLOW_ERROR: &str = "No se pudo seguir la colección.";
const UNFOLLOW_ERROR: &str = "No se pudo dejar de seguir la colección.";

type Reply = Result<Response, ApiError>;
type Catalog = State<Option<CatalogClient>>;
/// `Err` interior: cuerpo del error de PostgREST (nunca llega al navegador).
type Db = Result<Result<Value, Value>, Failure>;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
        .route("/api/collections/public", get(public_collections))
        .route("/api/collections/reader", post(create_reader))
        .route("/api/collections/{id}/like", put(like).delete(unlike))
        .route("/api/collections/library", post(create_library))
        .route(
            "/api/collections/library/profile/{profile_id}",
            get(profile_collections),
        )
        .route(
            "/api/collections/library/{id}",
            put(update_library).delete(delete_library),
        )
        .route(
            "/api/collections/library/{id}/follow",
            put(follow).delete(unfollow),
        )
}

async fn db(
    catalog: &CatalogClient,
    token: Option<&str>,
    method: Method,
    table: &str,
    query: &[(&str, String)],
    body: Option<&Value>,
) -> Db {
    let mut request = catalog
        .client
        .request(method, format!("{}/rest/v1/{table}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .header("prefer", "return=representation")
        .query(query);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(body) = body {
        request = request.json(body);
    }
    let mut response = request.send().await.map_err(|_| Failure::Upstream)?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(Failure::Unauthorized);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Failure::Upstream)? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(Failure::Upstream);
        }
        bytes.extend_from_slice(&chunk);
    }
    if !status.is_success() {
        return Ok(Err(serde_json::from_slice(&bytes).unwrap_or(Value::Null)));
    }
    if bytes.is_empty() {
        return Ok(Ok(Value::Null));
    }
    serde_json::from_slice(&bytes)
        .map(Ok)
        .map_err(|_| Failure::Upstream)
}

/// Fallo propio de cada acción; los de sesión conservan su código.
fn fail(failure: Failure, message: &'static str) -> ApiError {
    match failure {
        Failure::Upstream => api_error(StatusCode::BAD_GATEWAY, message),
        other => other.into(),
    }
}

fn rows(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// Filas de una lectura secundaria: como el original, un fallo es lista vacía.
fn lenient(result: Db) -> Vec<Value> {
    match result {
        Ok(Ok(Value::Array(rows))) => rows,
        _ => Vec::new(),
    }
}

/// `String(value ?? "").trim()` para textos y números.
fn clean(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// `slice(0, max)` en unidades UTF-16, sin partir caracteres.
fn cut(value: String, max: usize) -> String {
    let mut used = 0;
    value
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= max
        })
        .collect()
}

/// Identificadores de libro sin repetir, conservando el orden.
fn book_ids(value: Option<&Value>, max: usize) -> Result<Vec<String>, Failure> {
    let mut seen = HashSet::new();
    let ids: Vec<String> = value
        .map(rows)
        .unwrap_or_default()
        .iter()
        .map(|id| clean(Some(id)))
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .take(max)
        .collect();
    if ids.iter().any(|id| id.len() > MAX_BOOK_ID) {
        return Err(Failure::Invalid("Hay un libro que no es válido."));
    }
    Ok(ids)
}

/// Filtro `in.(...)` con cada valor entrecomillado.
fn in_list<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = values
        .map(|v| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    format!("in.({})", quoted.join(","))
}

fn uuid<'a>(id: &'a str, message: &'static str) -> Result<&'a str, Failure> {
    safe_uuid(id).then_some(id).ok_or(Failure::Invalid(message))
}

/// Id de la sesión si la hay y tiene perfil.
async fn viewer(catalog: &CatalogClient, token: &str) -> Result<Option<String>, Failure> {
    Ok(current_profile(catalog, token)
        .await?
        .and_then(|p| p.get("id").and_then(Value::as_str).map(str::to_owned)))
}

/// Como `addCollectionDetails`: libros en orden, número de me gusta y `liked`.
async fn details(
    catalog: &CatalogClient,
    token: Option<&str>,
    mut collections: Vec<Value>,
    user: Option<&str>,
) -> Vec<Value> {
    if collections.is_empty() {
        return collections;
    }
    let ids = in_list(collections.iter().filter_map(|row| row["id"].as_str()));
    let book_query = [
        ("select", "collection_id,book_id,sort_order".to_owned()),
        ("collection_id", ids.clone()),
        ("order", "sort_order.asc".to_owned()),
    ];
    let like_query = [
        ("select", "collection_id,user_id".to_owned()),
        ("collection_id", ids),
    ];
    let (links, likes) = tokio::join!(
        db(catalog, token, Method::GET, BOOKS, &book_query, None),
        db(catalog, token, Method::GET, LIKES, &like_query, None),
    );
    let (links, likes) = (lenient(links), lenient(likes));
    let mut seen = HashSet::new();
    let wanted: Vec<String> = links
        .iter()
        .map(|row| clean(row.get("book_id")))
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .collect();
    let books = if wanted.is_empty() {
        Vec::new()
    } else {
        let query = [
            ("select", BOOK_FIELDS.to_owned()),
            ("id", in_list(wanted.iter().map(String::as_str))),
        ];
        lenient(db(catalog, token, Method::GET, "books", &query, None).await)
    };
    let books: HashMap<String, Value> = books
        .into_iter()
        .map(|book| (clean(book.get("id")), book))
        .collect();
    for row in &mut collections {
        let own = |other: &&Value| other["collection_id"] == row["id"];
        let shelf: Vec<&Value> = links
            .iter()
            .filter(own)
            .filter_map(|link| books.get(&clean(link.get("book_id"))))
            .collect();
        let likers: Vec<&Value> = likes.iter().filter(own).map(|l| &l["user_id"]).collect();
        let liked = user.is_some_and(|user| likers.iter().any(|id| id.as_str() == Some(user)));
        let (shelf, count) = (json!(shelf), likers.len());
        if let Some(object) = row.as_object_mut() {
            object.insert("books".into(), shelf);
            object.insert("likes".into(), json!(count));
            object.insert("liked".into(), json!(liked));
        }
    }
    collections
}

/// `GET /api/collections/public`: también para visitantes.
async fn public_collections(
    State(catalog): Catalog,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers);
    let limit = params
        .get("limit")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|n| *n != 0)
        .unwrap_or(12)
        .clamp(1, 30);
    let mut query = vec![
        ("select", FIELDS.to_owned()),
        ("is_public", "eq.true".to_owned()),
        ("order", "is_curated.desc,created_at.desc".to_owned()),
        ("limit", limit.to_string()),
    ];
    if let Some(creator) = params.get("creator_id").filter(|v| !v.is_empty()) {
        query.push(("creator_id", format!("eq.{}", uuid(creator, LOAD_ERROR)?)));
    }
    let found = db(&catalog, token, Method::GET, COLLECTIONS, &query, None)
        .await
        .map_err(|f| fail(f, LOAD_ERROR))?
        .map_err(|_| fail(Failure::Upstream, LOAD_ERROR))?;
    let user = match token {
        Some(token) => viewer(&catalog, token).await.ok().flatten(),
        None => None,
    };
    let collections = details(&catalog, token, rows(&found).to_vec(), user.as_deref()).await;
    Ok(private(json!({"ok": true, "collections": collections})))
}

async fn set_like(
    catalog: Option<CatalogClient>,
    headers: &HeaderMap,
    id: &str,
    on: bool,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(headers).ok_or(Failure::Unauthorized)?;
    let id = uuid(id, LIKE_ERROR)?;
    let user = user_id(&catalog, token)
        .await
        .map_err(|f| fail(f, LIKE_ERROR))?;
    let result = if on {
        let row = json!({"collection_id": id, "user_id": user});
        db(&catalog, Some(token), Method::POST, LIKES, &[], Some(&row)).await
    } else {
        let query = [
            ("collection_id", format!("eq.{id}")),
            ("user_id", format!("eq.{user}")),
        ];
        db(&catalog, Some(token), Method::DELETE, LIKES, &query, None).await
    };
    result
        .map_err(|f| fail(f, LIKE_ERROR))?
        .map_err(|_| fail(Failure::Upstream, LIKE_ERROR))?;
    Ok(private(json!({"ok": true, "liked": on})))
}

/// `PUT /api/collections/{id}/like`.
async fn like(State(catalog): Catalog, Path(id): Path<String>, headers: HeaderMap) -> Reply {
    set_like(catalog, &headers, &id, true).await
}

/// `DELETE /api/collections/{id}/like`.
async fn unlike(State(catalog): Catalog, Path(id): Path<String>, headers: HeaderMap) -> Reply {
    set_like(catalog, &headers, &id, false).await
}

/// `POST /api/collections/reader`. Como el original, si fallan los libros la
/// colección ya creada se conserva.
async fn create_reader(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let title = clean(body.get("title"));
    let description = clean(body.get("description"));
    let ids = book_ids(body.get("book_ids"), 30)?;
    if title.encode_utf16().count() < 3 {
        return Err(Failure::Invalid("Pon un título un poco más descriptivo.").into());
    }
    if title.len() > MAX_READER_TEXT || description.len() > MAX_READER_TEXT {
        return Err(Failure::Invalid(CREATE_ERROR).into());
    }
    let user = user_id(&catalog, token)
        .await
        .map_err(|f| fail(f, CREATE_ERROR))?;
    let row =
        json!({"creator_id": user, "title": title, "description": description, "is_public": true});
    let select = [("select", FIELDS.to_owned())];
    let created = db(
        &catalog,
        Some(token),
        Method::POST,
        COLLECTIONS,
        &select,
        Some(&row),
    )
    .await
    .map_err(|f| fail(f, CREATE_ERROR))?
    .map_err(|_| fail(Failure::Upstream, CREATE_ERROR))?;
    let collection = rows(&created)
        .first()
        .filter(|row| row["id"].is_string())
        .cloned()
        .ok_or_else(|| fail(Failure::Upstream, CREATE_ERROR))?;
    if !ids.is_empty() {
        let links: Vec<Value> = ids
            .iter()
            .enumerate()
            .map(|(order, book)| {
                json!({"collection_id": collection["id"], "book_id": book, "sort_order": order})
            })
            .collect();
        db(
            &catalog,
            Some(token),
            Method::POST,
            BOOKS,
            &[],
            Some(&json!(links)),
        )
        .await
        .map_err(|f| fail(f, BOOKS_ERROR))?
        .map_err(|_| fail(Failure::Upstream, BOOKS_ERROR))?;
    }
    let collection = details(&catalog, Some(token), vec![collection], Some(&user))
        .await
        .pop();
    Ok(private(json!({"ok": true, "collection": collection})))
}

/// El mismo criterio que `collectionUnavailable`: el esquema aún no existe.
fn unavailable(error: &Value) -> bool {
    let code = error["code"].as_str().unwrap_or_default().trim();
    let message = error["message"].as_str().unwrap_or_default().to_lowercase();
    let mentions = [
        LIBRARY,
        LIBRARY_BOOKS,
        FOLLOWS,
        "get_library_collection_follower_counts",
        "set_library_collection_books",
    ]
    .iter()
    .any(|name| message.contains(name));
    ["42P01", "PGRST202", "PGRST205"].contains(&code)
        || (mentions && (message.contains("does not exist") || message.contains("schema cache")))
}

/// Aviso de esquema ausente: el adaptador lanza `CollectionUnavailableError`.
fn missing() -> Reply {
    Ok(private(json!({"ok": true, "unavailable": true})))
}

/// `GET /api/collections/library/profile/{profile_id}`: también para visitantes.
async fn profile_collections(
    State(catalog): Catalog,
    Path(profile_id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers);
    let owner = uuid(&profile_id, LOAD_ERROR)?;
    let user = match token {
        Some(token) => viewer(&catalog, token)
            .await
            .map_err(|f| fail(f, LOAD_ERROR))?,
        None => None,
    };
    let viewer_id = user.clone().unwrap_or_default();
    let empty = || {
        Ok(private(json!({
            "ok": true, "available": false, "unavailable": true,
            "collections": [], "viewerId": viewer_id,
        })))
    };
    let mut query = vec![
        ("select", LIBRARY_FIELDS.to_owned()),
        ("owner_id", format!("eq.{owner}")),
        ("order", "updated_at.desc".to_owned()),
    ];
    // Además de RLS: a otras personas solo se les piden las públicas.
    if viewer_id != owner {
        query.push(("visibility", "eq.public".to_owned()));
    }
    let found = match db(&catalog, token, Method::GET, LIBRARY, &query, None)
        .await
        .map_err(|f| fail(f, LOAD_ERROR))?
    {
        Ok(found) => found,
        Err(error) if unavailable(&error) => return empty(),
        Err(_) => return Err(fail(Failure::Upstream, LOAD_ERROR)),
    };
    let mut collections = rows(&found).to_vec();
    let ids: Vec<&str> = collections
        .iter()
        .filter_map(|r| r["id"].as_str())
        .collect();
    let mut books = Value::Null;
    let mut counts = Value::Null;
    let mut followed = Value::Null;
    if !ids.is_empty() {
        let filter = in_list(ids.iter().copied());
        let book_query = [
            ("select", LIBRARY_BOOK_FIELDS.to_owned()),
            ("collection_id", filter.clone()),
            ("order", "sort_order.asc".to_owned()),
        ];
        let args = json!({"target_collection_ids": ids});
        let follow_query = [
            ("select", "collection_id".to_owned()),
            ("user_id", format!("eq.{viewer_id}")),
            ("collection_id", filter),
        ];
        let results = tokio::join!(
            db(
                &catalog,
                token,
                Method::GET,
                LIBRARY_BOOKS,
                &book_query,
                None
            ),
            db(
                &catalog,
                token,
                Method::POST,
                "rpc/get_library_collection_follower_counts",
                &[],
                Some(&args),
            ),
            async {
                if viewer_id.is_empty() {
                    return Ok(Ok(Value::Null));
                }
                db(&catalog, token, Method::GET, FOLLOWS, &follow_query, None).await
            },
        );
        for (target, result) in [
            (&mut books, results.0),
            (&mut counts, results.1),
            (&mut followed, results.2),
        ] {
            match result.map_err(|f| fail(f, LOAD_ERROR))? {
                Ok(value) => *target = value,
                Err(error) if unavailable(&error) => return empty(),
                Err(_) => return Err(fail(Failure::Upstream, LOAD_ERROR)),
            }
        }
    }
    for row in &mut collections {
        let own = |other: &&Value| other["collection_id"] == row["id"];
        let shelf: Vec<Value> = rows(&books)
            .iter()
            .filter(own)
            .map(|link| {
                let mut book = link["books"].as_object().cloned().unwrap_or_default();
                for key in ["collection_id", "book_id", "sort_order", "added_at"] {
                    book.insert(key.into(), link[key].clone());
                }
                Value::Object(book)
            })
            .collect();
        let count = rows(&counts)
            .iter()
            .find(own)
            .map_or(json!(0), |c| c["follower_count"].clone());
        let follows = rows(&followed).iter().any(|f| own(&f));
        let is_owner = !viewer_id.is_empty() && row["owner_id"].as_str() == Some(&viewer_id);
        if let Some(object) = row.as_object_mut() {
            object.insert("books".into(), json!(shelf));
            object.insert("follower_count".into(), count);
            object.insert("followed_by_viewer".into(), json!(follows));
            object.insert("is_owner".into(), json!(is_owner));
        }
    }
    Ok(private(json!({
        "ok": true, "available": true, "viewerId": viewer_id, "collections": collections,
    })))
}

/// Errores al guardar, con los mismos mensajes que `saveLibraryCollection`.
fn save_error(error: &Value) -> Reply {
    if unavailable(error) {
        return missing();
    }
    if error["code"] == "23505" {
        return Err(api_error(
            StatusCode::CONFLICT,
            "Ya tienes una colección con ese nombre.",
        ));
    }
    let message = BOOK_ERRORS.iter().find(|m| error["message"] == **m);
    Err(api_error(
        StatusCode::BAD_REQUEST,
        message.copied().unwrap_or(SAVE_ERROR),
    ))
}

async fn save_library(
    catalog: Option<CatalogClient>,
    headers: &HeaderMap,
    id: Option<&str>,
    body: &Value,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(headers).ok_or(Failure::Unauthorized)?;
    let id = id.map(|id| uuid(id, SAVE_ERROR)).transpose()?;
    // Misma normalización que `normalizeDraft`.
    let name = cut(clean(body.get("name")), 80);
    let description = cut(clean(body.get("description")), 280);
    let visibility = if body["visibility"] == "public" {
        "public"
    } else {
        "private"
    };
    let accent = clean(body.get("accent_color")).to_lowercase();
    let accent = ACCENTS
        .iter()
        .find(|color| **color == accent)
        .unwrap_or(&ACCENTS[0]);
    let books = book_ids(body.get("book_ids"), 200)?;
    if name.is_empty() {
        return Err(Failure::Invalid("Ponle un nombre a la colección.").into());
    }
    let user = user_id(&catalog, token)
        .await
        .map_err(|f| fail(f, SAVE_ERROR))?;
    let mut row = json!({
        "name": name, "description": description,
        "accent_color": accent, "visibility": visibility,
    });
    let mut query = vec![("select", "id".to_owned())];
    let method = if let Some(id) = id {
        row["updated_at"] = json!(now_utc_iso());
        query.push(("id", format!("eq.{id}")));
        query.push(("owner_id", format!("eq.{user}")));
        Method::PATCH
    } else {
        row["owner_id"] = json!(user);
        Method::POST
    };
    let saved = match db(&catalog, Some(token), method, LIBRARY, &query, Some(&row))
        .await
        .map_err(|f| fail(f, SAVE_ERROR))?
    {
        Ok(saved) => saved,
        Err(error) => return save_error(&error),
    };
    let Some(saved_id) = rows(&saved).first().and_then(|r| r["id"].as_str()) else {
        return Err(api_error(StatusCode::NOT_FOUND, SAVE_ERROR));
    };
    let args = json!({"target_collection_id": saved_id, "target_book_ids": books});
    let replaced = db(
        &catalog,
        Some(token),
        Method::POST,
        "rpc/set_library_collection_books",
        &[],
        Some(&args),
    )
    .await;
    if !matches!(replaced, Ok(Ok(_))) && id.is_none() {
        // Deshacer la colección recién creada; el error que se muestra es el de los libros.
        let undo = [
            ("id", format!("eq.{saved_id}")),
            ("owner_id", format!("eq.{user}")),
        ];
        let _ = db(&catalog, Some(token), Method::DELETE, LIBRARY, &undo, None).await;
    }
    match replaced.map_err(|f| fail(f, SAVE_ERROR))? {
        Ok(_) => Ok(private(json!({"ok": true, "id": saved_id}))),
        Err(error) => save_error(&error),
    }
}

/// `POST /api/collections/library`.
async fn create_library(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    save_library(catalog, &headers, None, &body).await
}

/// `PUT /api/collections/library/{id}`.
async fn update_library(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    save_library(catalog, &headers, Some(&id), &body).await
}

/// `DELETE /api/collections/library/{id}`: solo las propias.
async fn delete_library(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = uuid(&id, DELETE_ERROR)?;
    let user = user_id(&catalog, token)
        .await
        .map_err(|f| fail(f, DELETE_ERROR))?;
    let query = [
        ("id", format!("eq.{id}")),
        ("owner_id", format!("eq.{user}")),
    ];
    match db(&catalog, Some(token), Method::DELETE, LIBRARY, &query, None)
        .await
        .map_err(|f| fail(f, DELETE_ERROR))?
    {
        Ok(_) => Ok(private(json!({"ok": true}))),
        Err(error) if unavailable(&error) => missing(),
        Err(_) => Err(fail(Failure::Upstream, DELETE_ERROR)),
    }
}

async fn set_follow(
    catalog: Option<CatalogClient>,
    headers: &HeaderMap,
    id: &str,
    on: bool,
) -> Reply {
    let message = if on { FOLLOW_ERROR } else { UNFOLLOW_ERROR };
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(headers).ok_or(Failure::Unauthorized)?;
    let id = uuid(id, message)?;
    let user = user_id(&catalog, token)
        .await
        .map_err(|f| fail(f, message))?;
    let result = if on {
        let row = json!({"collection_id": id, "user_id": user});
        db(
            &catalog,
            Some(token),
            Method::POST,
            FOLLOWS,
            &[],
            Some(&row),
        )
        .await
    } else {
        let query = [
            ("collection_id", format!("eq.{id}")),
            ("user_id", format!("eq.{user}")),
        ];
        db(&catalog, Some(token), Method::DELETE, FOLLOWS, &query, None).await
    };
    match result.map_err(|f| fail(f, message))? {
        Ok(_) => Ok(private(json!({"ok": true}))),
        Err(error) if unavailable(&error) => missing(),
        Err(_) => Err(fail(Failure::Upstream, message)),
    }
}

/// `PUT /api/collections/library/{id}/follow`.
async fn follow(State(catalog): Catalog, Path(id): Path<String>, headers: HeaderMap) -> Reply {
    set_follow(catalog, &headers, &id, true).await
}

/// `DELETE /api/collections/library/{id}/follow`.
async fn unfollow(State(catalog): Catalog, Path(id): Path<String>, headers: HeaderMap) -> Reply {
    set_follow(catalog, &headers, &id, false).await
}
