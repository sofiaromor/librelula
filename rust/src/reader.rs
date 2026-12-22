//! Actividad de Inicio, lector de ebooks y lomos personales.
//!
//! Reproduce las consultas y escrituras de `homeDashboardApiImpl.js`,
//! `readerApi.js`, `library.js` (lomos) y `searchClubBooks`. Los archivos se
//! siguen subiendo, firmando y borrando en el navegador: aquí solo llegan sus
//! rutas, que deben estar en la carpeta de la propia persona. Todo lo privado
//! se filtra además por la persona de la sesión, aunque RLS ya lo haga.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
    routing::{delete, get, post, put},
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ApiError, CatalogClient, api_error,
    library_writes::now_utc_iso,
    session::{Failure, bearer_token, current_profile, private, safe_uuid, unconfigured},
};

type Reply = Result<Response, ApiError>;
type Catalog = State<Option<CatalogClient>>;

const MAX_BYTES: usize = 4_000_000;
const MAX_ID: usize = 200;
const MAX_LOCATOR: usize = 20_000;
const MAX_DOCUMENT: u64 = 104_857_600;

const SIGN_IN_HOME: &str = "Inicia sesión para ver tu inicio lector.";
const SIGN_IN_READER: &str = "Inicia sesión para usar el lector.";
const SIGN_IN_SPINE: &str = "Inicia sesión para guardar un lomo personal.";
const NO_PROFILE: &str = "No se pudo cargar tu perfil lector.";
const NO_READER: &str = "No se pudo acceder al lector.";
const NO_SCHEMA: &str =
    "El lector todavía no está activado en Supabase. Ejecuta la migración reader-documents-v1.sql.";
const NO_BOOK: &str = "No se ha indicado el libro.";
const NO_SEARCH: &str = "No se pudieron buscar libros del catálogo.";
const NO_THREAD: &str = "No se pudo cargar tu recorrido lector.";

const DOCUMENT_FIELDS: &str =
    "id,book_id,format,original_name,storage_path,mime_type,size_bytes,created_at,updated_at";
const PROGRESS_FIELDS: &str = "owner_id,book_id,document_id,progress,locator,current_page,current_chapter,created_at,updated_at";
const ANNOTATION_FIELDS: &str = "id,book_id,document_id,kind,quote,note,locator,page,color,spoiler,shared_post_id,created_at,updated_at";
const SPINE_FIELDS: &str = "book_id,storage_path,crop_x,crop_y,crop_zoom,show_text";
const CLUB_BOOK_FIELDS: &str = "id,title,author,cover,pages,genre,year,saga_name,saga_number";

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
        .route("/api/me/reader/weekly-goal", put(weekly_goal))
        .route("/api/me/reader/progress-log", post(progress_log))
        .route("/api/me/reader/post-books", get(post_books))
        .route("/api/me/reader/posts", post(publish_post))
        .route("/api/me/reader/thread", get(thread))
        .route("/api/me/reader/likes", post(toggle_like))
        .route("/api/me/reader/comments", post(add_comment))
        .route("/api/me/reader/assets", get(assets))
        .route(
            "/api/me/reader/documents",
            get(documents).post(save_document),
        )
        .route("/api/me/reader/documents/{id}", delete(delete_document))
        .route("/api/me/reader/state", get(book_state))
        .route("/api/me/reader/progress", put(save_progress))
        .route("/api/me/reader/annotations", post(create_annotation))
        .route("/api/me/reader/annotations/{id}", delete(delete_annotation))
        .route(
            "/api/me/reader/annotations/{id}/share",
            put(share_annotation),
        )
        .route(
            "/api/me/reader/spines",
            get(spines)
                .put(save_spine)
                .patch(crop_spine)
                .delete(delete_spine),
        )
        .route("/api/me/reader/club-books", get(club_books))
}

// ---------------------------------------------------------------- Sesión y Supabase

fn upstream(message: &str) -> ApiError {
    api_error(StatusCode::BAD_GATEWAY, message)
}

fn invalid(message: &'static str) -> ApiError {
    Failure::Invalid(message).into()
}

struct Me<'a> {
    catalog: &'a CatalogClient,
    token: &'a str,
}

struct Profile {
    id: String,
    legacy_id: Option<i64>,
}

impl Profile {
    fn legacy(&self) -> Result<i64, ApiError> {
        self.legacy_id
            .filter(|id| *id != 0)
            .ok_or_else(|| upstream(NO_PROFILE))
    }
}

/// Token con forma válida; si no lo hay, 401 con el mensaje de la función.
fn me<'a>(
    catalog: &'a Option<CatalogClient>,
    headers: &'a HeaderMap,
    sign_in: &str,
) -> Result<Me<'a>, ApiError> {
    let catalog = catalog.as_ref().ok_or_else(unconfigured)?;
    let token =
        bearer_token(headers).ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, sign_in))?;
    Ok(Me { catalog, token })
}

impl Me<'_> {
    async fn profile(&self) -> Result<Profile, ApiError> {
        let row =
            current_profile(self.catalog, self.token)
                .await
                .map_err(|failure| match failure {
                    Failure::Upstream => upstream(NO_PROFILE),
                    other => other.into(),
                })?;
        let id = row
            .as_ref()
            .and_then(|r| r.get("id"))
            .and_then(Value::as_str)
            .ok_or_else(|| upstream(NO_PROFILE))?;
        Ok(Profile {
            id: id.to_owned(),
            legacy_id: row
                .as_ref()
                .and_then(|r| r.get("legacy_id"))
                .and_then(Value::as_i64),
        })
    }

    async fn db(
        &self,
        method: Method,
        table: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
        prefer: &str,
    ) -> Result<Result<Value, Value>, Failure> {
        request(
            self.catalog,
            Some(self.token),
            method,
            table,
            query,
            body,
            prefer,
        )
        .await
    }

    /// Lectura o escritura que devuelve filas; cualquier fallo es `message`.
    async fn rows(
        &self,
        method: Method,
        table: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
        message: &str,
    ) -> Result<Vec<Value>, ApiError> {
        match self.db(method, table, query, body, RETURN).await {
            Ok(Ok(Value::Array(rows))) => Ok(rows),
            Err(Failure::Unauthorized) => Err(Failure::Unauthorized.into()),
            _ => Err(upstream(message)),
        }
    }

    /// Como `rows`, pero distingue el esquema del lector sin aplicar.
    async fn reader(
        &self,
        method: Method,
        table: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
        prefer: &str,
    ) -> Result<Vec<Value>, ApiError> {
        match self.db(method, table, query, body, prefer).await {
            Ok(Ok(Value::Array(rows))) => Ok(rows),
            Ok(Ok(Value::Null)) => Ok(Vec::new()),
            Ok(Err(error)) if missing_reader_schema(&error) => {
                Err(api_error(StatusCode::SERVICE_UNAVAILABLE, NO_SCHEMA))
            }
            Err(Failure::Unauthorized) => Err(Failure::Unauthorized.into()),
            _ => Err(upstream(NO_READER)),
        }
    }
}

const RETURN: &str = "return=representation";
const UPSERT: &str = "resolution=merge-duplicates,return=representation";

/// Petición a Supabase (con la sesión o como visitante). `Ok(Err(..))` conserva
/// el error de PostgREST, que nunca sale hacia el navegador.
async fn request(
    catalog: &CatalogClient,
    token: Option<&str>,
    method: Method,
    table: &str,
    query: &[(&str, String)],
    body: Option<&Value>,
    prefer: &str,
) -> Result<Result<Value, Value>, Failure> {
    let mut request = catalog
        .client
        .request(method, format!("{}/rest/v1/{table}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .header("prefer", prefer)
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
        return Ok(Err(serde_json::from_slice(&bytes).unwrap_or_default()));
    }
    if bytes.is_empty() {
        return Ok(Ok(Value::Null));
    }
    serde_json::from_slice(&bytes)
        .map(Ok)
        .map_err(|_| Failure::Upstream)
}

/// Visitante o sesión: un token mal formado se rechaza en vez de ignorarse.
fn visitor<'a>(
    catalog: &'a Option<CatalogClient>,
    headers: &'a HeaderMap,
) -> Result<(&'a CatalogClient, Option<&'a str>), ApiError> {
    let catalog = catalog.as_ref().ok_or_else(unconfigured)?;
    let token = match headers.get(header::AUTHORIZATION) {
        Some(_) => Some(bearer_token(headers).ok_or(Failure::Unauthorized)?),
        None => None,
    };
    Ok((catalog, token))
}

/// Igual que `isMissingReaderSchema` de `readerApi.js`.
fn missing_reader_schema(error: &Value) -> bool {
    let field = |key| error.get(key).and_then(Value::as_str).unwrap_or_default();
    let message = field("message").to_ascii_lowercase();
    matches!(field("code"), "42P01" | "PGRST205")
        || [
            "reader_documents",
            "reader_book_progress",
            "reader_annotations",
        ]
        .iter()
        .any(|table| message.contains(table))
}

fn first(rows: Vec<Value>) -> Option<Value> {
    rows.into_iter().next()
}

// ---------------------------------------------------------------- Validación

fn text<'a>(body: &'a Value, key: &str) -> &'a str {
    body.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
}

fn flag(body: &Value, key: &str) -> bool {
    body.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn within(value: &str, max: usize) -> bool {
    value.chars().count() <= max
}

/// Id de libro: texto corto. Siempre viaja tras `eq.` o dentro del JSON.
fn book(value: &str) -> Result<&str, ApiError> {
    let id = value.trim();
    if id.is_empty() || !within(id, MAX_ID) || id.chars().any(char::is_control) {
        return Err(invalid(NO_BOOK));
    }
    Ok(id)
}

fn uuid<'a>(value: &'a str, message: &'static str) -> Result<&'a str, ApiError> {
    if safe_uuid(value) {
        Ok(value)
    } else {
        Err(invalid(message))
    }
}

fn optional_uuid(body: &Value, key: &str) -> Result<Option<String>, ApiError> {
    match body.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) if safe_uuid(id) => Ok(Some(id.clone())),
        _ => Err(invalid("El documento no es válido.")),
    }
}

/// `null` o un entero de página a partir de 1.
fn optional_page(body: &Value, key: &str) -> Result<Option<i64>, ApiError> {
    match body.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_i64()
            .filter(|n| (1..=i64::from(i32::MAX)).contains(n))
            .map(Some)
            .ok_or_else(|| invalid("La página no es válida.")),
    }
}

fn percent(body: &Value, key: &str) -> Result<i64, ApiError> {
    body.get(key)
        .and_then(Value::as_i64)
        .filter(|n| (0..=100).contains(n))
        .ok_or_else(|| invalid("El progreso no es válido."))
}

fn locator(body: &Value) -> Result<Value, ApiError> {
    match body.get("locator") {
        None | Some(Value::Null) => Ok(json!({})),
        Some(value @ Value::Object(map))
            if map.len() <= 12 && value.to_string().len() <= MAX_LOCATOR =>
        {
            Ok(value.clone())
        }
        _ => Err(invalid("La posición de lectura no es válida.")),
    }
}

fn digits(value: &str) -> bool {
    (1..=19).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit())
}

/// Las claves que forman `homeDashboardFastApi.js` y `home.rs`.
fn activity_key(value: &str) -> bool {
    let Some((kind, rest)) = value.split_once(':') else {
        return false;
    };
    if value.len() > 100 {
        return false;
    }
    match kind {
        "post" => safe_uuid(rest),
        "progress" | "review" => digits(rest),
        "status" => {
            let mut parts = rest.splitn(3, ':');
            let (id, status, date) = (parts.next(), parts.next(), parts.next());
            id.is_some_and(digits)
                && matches!(status, Some("reading" | "rereading" | "completed"))
                && date.is_some_and(|date| {
                    !date.is_empty()
                        && date.bytes().all(|b| {
                            b.is_ascii_digit()
                                || matches!(b, b'-' | b':' | b'.' | b'+' | b'T' | b'Z' | b' ')
                        })
                })
        }
        _ => false,
    }
}

/// `crypto.randomUUID()` o `${Date.now()}-${hex}`.
fn unique_name(value: &str) -> bool {
    safe_uuid(value)
        || value.split_once('-').is_some_and(|(time, hex)| {
            digits(time)
                && (1..=20).contains(&hex.len())
                && hex.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

/// Segmento de carpeta como los construye el JS: todo lo que no sea seguro
/// pasa a un único guion.
fn slug(value: &str, fallback: &str, max: usize, trim: &[char]) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in value.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            if gap {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    if gap {
        out.push('-');
    }
    let clean: String = out.trim_matches(trim).chars().take(max).collect();
    if clean.is_empty() {
        fallback.to_owned()
    } else {
        clean
    }
}

/// Imagen de una publicación: `{persona}/{nombre}.{ext}`.
fn own_post_image(path: &str, user: &str) -> bool {
    path.strip_prefix(user)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|name| name.split_once('.'))
        .is_some_and(|(name, ext)| {
            unique_name(name)
                && (1..=16).contains(&ext.len())
                && ext
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Documento del lector: `{persona}/{libro}/{nombre}.{formato}`.
fn own_document(path: &str, user: &str, book_id: &str, format: &str) -> bool {
    let folder = slug(book_id, "book", 80, &['-']);
    path.strip_prefix(&format!("{user}/{folder}/"))
        .and_then(|name| name.strip_suffix(format))
        .and_then(|name| name.strip_suffix('.'))
        .is_some_and(unique_name)
}

/// Lomo personal: `{persona}/{libro}/spine-{ms}.{jpg|png|webp}`.
fn own_spine(path: &str, user: &str, book_id: &str) -> bool {
    let mut parts = path.split('/');
    let (Some(owner), Some(folder), Some(name), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    // El JS quita los acentos antes: con ids no ASCII solo se mira el formato.
    let folder_ok = if book_id.is_ascii() {
        folder == slug(book_id, "book", 120, &['-', '_'])
    } else {
        (1..=120).contains(&folder.len())
            && folder
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    };
    owner == user
        && folder_ok
        && name
            .strip_prefix("spine-")
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(time, ext)| digits(time) && matches!(ext, "jpg" | "png" | "webp"))
}

// ---------------------------------------------------------------- Actividad de Inicio

/// `PUT /api/me/reader/weekly-goal`.
async fn weekly_goal(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_HOME)?;
    let goal = body
        .get("page_goal")
        .and_then(Value::as_i64)
        .filter(|n| (1..=10_000).contains(n))
        .ok_or_else(|| invalid("La meta semanal no es válida."))?;
    let legacy = me.profile().await?.legacy()?;
    let row = json!({"legacy_user_id": legacy, "page_goal": goal, "updated_at": now_utc_iso()});
    let message = "No se pudo guardar tu meta semanal.";
    let query = [
        ("on_conflict", "legacy_user_id".to_owned()),
        ("select", "page_goal".to_owned()),
    ];
    let saved = match me
        .db(
            Method::POST,
            "reading_weekly_goals",
            &query,
            Some(&row),
            UPSERT,
        )
        .await
    {
        Ok(Ok(Value::Array(rows))) => first(rows).ok_or_else(|| upstream(message))?,
        Err(Failure::Unauthorized) => return Err(Failure::Unauthorized.into()),
        _ => return Err(upstream(message)),
    };
    Ok(private(
        json!({"ok": true, "page_goal": saved["page_goal"]}),
    ))
}

/// `POST /api/me/reader/progress-log`. Como en la web, si el registro falla no
/// hay error: `entry` llega como `null`.
async fn progress_log(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_HOME)?;
    let book_id = book(text(&body, "book_id"))?;
    let previous = percent(&body, "previous_progress")?;
    let next = percent(&body, "new_progress")?;
    let pages = body
        .get("total_pages")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, 1_000_000.0);
    let note = text(&body, "note");
    if !within(note, 1200) {
        return Err(invalid("La nota es demasiado larga."));
    }
    let legacy = me.profile().await?.legacy()?;
    if next == previous {
        return Ok(private(json!({"ok": true, "entry": null})));
    }
    let page = |progress: i64| (pages * progress as f64 / 100.0).round() as i64;
    let row = json!({
        "legacy_user_id": legacy,
        "book_id": book_id,
        "previous_progress": previous,
        "new_progress": next,
        "pages_delta": (page(next) - page(previous)).max(0),
        "note": Some(note).filter(|n| !n.is_empty()),
        "spoiler": flag(&body, "spoiler"),
    });
    let query = [("select", "id".to_owned())];
    let entry = match me
        .db(
            Method::POST,
            "reading_progress_log",
            &query,
            Some(&row),
            RETURN,
        )
        .await
    {
        Ok(Ok(Value::Array(rows))) => first(rows),
        _ => None,
    };
    Ok(private(json!({"ok": true, "entry": entry})))
}

#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    search: String,
}

/// `GET /api/me/reader/post-books?search=`: el texto viaja dentro del JSON.
async fn post_books(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<Search>,
) -> Reply {
    let (catalog, token) = visitor(&catalog, &headers)?;
    let search: String = query.search.trim().chars().take(200).collect();
    if search.encode_utf16().count() < 2 {
        return Ok(private(json!({"ok": true, "books": []})));
    }
    let body = json!({
        "p_page": 1, "p_page_size": 8, "p_search": search, "p_genres": [],
        "p_genre_mode": "any", "p_year": null, "p_book_id": null,
    });
    let data = match request(
        catalog,
        token,
        Method::POST,
        "rpc/catalog_books_page",
        &[],
        Some(&body),
        RETURN,
    )
    .await
    {
        Ok(Ok(data)) => data,
        Err(Failure::Unauthorized) => return Err(Failure::Unauthorized.into()),
        _ => return Err(upstream(NO_SEARCH)),
    };
    let data = match data {
        Value::String(json) => serde_json::from_str(&json).map_err(|_| upstream(NO_SEARCH))?,
        data => data,
    };
    let books = data
        .get("books")
        .filter(|books| books.is_array())
        .cloned()
        .unwrap_or_else(|| json!([]));
    Ok(private(json!({"ok": true, "books": books})))
}

/// `POST /api/me/reader/posts`. La imagen ya está subida por el navegador.
async fn publish_post(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_HOME)?;
    let content = text(&body, "body");
    let image = body
        .get("image_path")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if content.is_empty() && image.is_empty() {
        return Err(invalid(
            "Escribe algo o añade una imagen antes de publicar.",
        ));
    }
    if !within(content, 1200) {
        return Err(invalid("La publicación es demasiado larga."));
    }
    let book_id = match text(&body, "book_id") {
        "" => None,
        id => Some(book(id)?),
    };
    let profile = me.profile().await?;
    profile.legacy()?;
    if !image.is_empty() && !own_post_image(image, &profile.id) {
        return Err(invalid("La imagen no es válida."));
    }
    let row = json!({
        "author_id": profile.id,
        "body": if content.is_empty() { "Compartió una imagen." } else { content },
        "spoiler": flag(&body, "spoiler"),
        "book_id": book_id,
        "image_path": Some(image).filter(|path| !path.is_empty()),
    });
    let message = "No se pudo publicar tu actividad.";
    let query = [("select", "id".to_owned())];
    let rows = me
        .rows(Method::POST, "reader_posts", &query, Some(&row), message)
        .await?;
    let item = first(rows).ok_or_else(|| upstream(message))?;
    Ok(private(json!({"ok": true, "item": item})))
}

#[derive(Deserialize)]
struct ThreadQuery {
    #[serde(default)]
    book_id: String,
    #[serde(default)]
    profile_id: String,
}

/// `GET /api/me/reader/thread`: la función SQL decide la privacidad; si aún no
/// existe, solo se puede ver el recorrido propio.
async fn thread(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<ThreadQuery>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_HOME)?;
    let book_id = book(&query.book_id)?;
    let target = query.profile_id.trim();
    if !target.is_empty() {
        uuid(target, NO_THREAD)?;
    }
    let profile = me.profile().await?;
    let legacy = profile.legacy()?;
    let target = if target.is_empty() {
        &profile.id
    } else {
        target
    };
    let body = json!({"p_book_id": book_id, "p_profile_id": target});
    match me
        .db(
            Method::POST,
            "rpc/reader_book_thread",
            &[],
            Some(&body),
            RETURN,
        )
        .await
    {
        Ok(Ok(rows)) => {
            let rows = if rows.is_array() { rows } else { json!([]) };
            return Ok(private(json!({"ok": true, "rows": rows})));
        }
        Err(Failure::Unauthorized) => return Err(Failure::Unauthorized.into()),
        _ => {}
    }
    if !target.eq_ignore_ascii_case(&profile.id) {
        return Err(upstream(
            "Este hilo todavía no está disponible. Aplica la migración de privacidad V9.",
        ));
    }
    let query = [
        (
            "select",
            "id,previous_progress,new_progress,pages_delta,note,spoiler,created_at".to_owned(),
        ),
        ("legacy_user_id", format!("eq.{legacy}")),
        ("book_id", format!("eq.{book_id}")),
        ("order", "created_at.desc".to_owned()),
    ];
    let rows = me
        .rows(Method::GET, "reading_progress_log", &query, None, NO_THREAD)
        .await?;
    Ok(private(json!({"ok": true, "legacy_rows": rows})))
}

/// `POST /api/me/reader/likes`: pone o quita el «me gusta» propio.
async fn toggle_like(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_HOME)?;
    let key = text(&body, "activity_key");
    if key.is_empty() {
        return Err(invalid("Falta la actividad."));
    }
    if !activity_key(key) {
        return Err(invalid("La actividad no es válida."));
    }
    let profile = me.profile().await?;
    profile.legacy()?;
    let mine = [
        ("activity_key", format!("eq.{key}")),
        ("user_id", format!("eq.{}", profile.id)),
    ];
    let table = "reader_activity_likes";
    let mut lookup = vec![("select", "activity_key".to_owned())];
    lookup.extend(mine.iter().cloned());
    let existing = me
        .rows(
            Method::GET,
            table,
            &lookup,
            None,
            "No se pudo actualizar el me gusta.",
        )
        .await?;
    let liked = existing.is_empty();
    if liked {
        let row = json!({"activity_key": key, "user_id": profile.id});
        me.rows(
            Method::POST,
            table,
            &[],
            Some(&row),
            "No se pudo dar me gusta.",
        )
        .await?;
    } else {
        me.rows(
            Method::DELETE,
            table,
            &mine,
            None,
            "No se pudo quitar el me gusta.",
        )
        .await?;
    }
    Ok(private(json!({"ok": true, "liked": liked})))
}

/// `POST /api/me/reader/comments`.
async fn add_comment(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_HOME)?;
    let (key, comment) = (text(&body, "activity_key"), text(&body, "body"));
    if key.is_empty() || comment.is_empty() {
        return Err(invalid("Escribe un comentario."));
    }
    if !activity_key(key) {
        return Err(invalid("La actividad no es válida."));
    }
    if !within(comment, 500) {
        return Err(invalid("El comentario es demasiado largo."));
    }
    let profile = me.profile().await?;
    profile.legacy()?;
    let row = json!({"activity_key": key, "user_id": profile.id, "body": comment});
    let message = "No se pudo publicar el comentario.";
    let query = [("select", "id".to_owned())];
    let rows = me
        .rows(
            Method::POST,
            "reader_activity_comments",
            &query,
            Some(&row),
            message,
        )
        .await?;
    let item = first(rows).ok_or_else(|| upstream(message))?;
    Ok(private(json!({"ok": true, "item": item})))
}

// ---------------------------------------------------------------- Lector

#[derive(Deserialize)]
struct BookQuery {
    #[serde(default)]
    book_id: String,
}

/// `GET /api/me/reader/assets?book_id=`: archivos del catálogo.
async fn assets(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<BookQuery>,
) -> Reply {
    let (catalog, token) = visitor(&catalog, &headers)?;
    let book_id = book(&query.book_id)?;
    let message = "No se pudo cargar el libro.";
    let query = [
        ("select", "id,pdf_file,epub_file".to_owned()),
        ("id", format!("eq.{book_id}")),
    ];
    let row = match request(catalog, token, Method::GET, "books", &query, None, RETURN).await {
        Ok(Ok(Value::Array(rows))) => first(rows),
        Err(Failure::Unauthorized) => return Err(Failure::Unauthorized.into()),
        _ => return Err(upstream(message)),
    };
    let row = row.unwrap_or_else(|| json!({"id": book_id, "pdf_file": "", "epub_file": ""}));
    Ok(private(json!({"ok": true, "book": row})))
}

/// `GET /api/me/reader/documents?book_id=`.
async fn documents(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<BookQuery>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    let book_id = book(&query.book_id)?;
    let profile = me.profile().await?;
    let query = [
        ("select", DOCUMENT_FIELDS.to_owned()),
        ("owner_id", format!("eq.{}", profile.id)),
        ("book_id", format!("eq.{book_id}")),
        ("order", "updated_at.desc".to_owned()),
    ];
    let rows = me
        .reader(Method::GET, "reader_documents", &query, None, RETURN)
        .await?;
    Ok(private(json!({"ok": true, "rows": rows})))
}

/// `POST /api/me/reader/documents`: solo la fila; el archivo ya está subido.
async fn save_document(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    let book_id = book(text(&body, "book_id"))?;
    let (format, mime) = match text(&body, "format") {
        "pdf" => ("pdf", "application/pdf"),
        "epub" => ("epub", "application/epub+zip"),
        _ => return Err(invalid("Elige un archivo ePub (.epub) o PDF (.pdf).")),
    };
    let name = text(&body, "original_name");
    if name.is_empty() || !within(name, 255) {
        return Err(invalid("El nombre del archivo no es válido."));
    }
    let size = body
        .get("size_bytes")
        .and_then(Value::as_u64)
        .filter(|n| (1..=MAX_DOCUMENT).contains(n))
        .ok_or_else(|| invalid("El archivo debe pesar menos de 100 MB."))?;
    let path = body
        .get("storage_path")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let profile = me.profile().await?;
    profile.legacy()?;
    if !own_document(path, &profile.id, book_id, format) {
        return Err(invalid("El documento no es válido."));
    }
    let row = json!({
        "owner_id": profile.id, "book_id": book_id, "format": format,
        "original_name": name, "storage_path": path, "mime_type": mime,
        "size_bytes": size, "updated_at": now_utc_iso(),
    });
    let query = [
        ("on_conflict", "owner_id,book_id,format".to_owned()),
        ("select", DOCUMENT_FIELDS.to_owned()),
    ];
    let rows = me
        .reader(Method::POST, "reader_documents", &query, Some(&row), UPSERT)
        .await?;
    let item = first(rows).ok_or_else(|| upstream(NO_READER))?;
    Ok(private(json!({"ok": true, "item": item})))
}

/// `DELETE /api/me/reader/documents/{id}`: solo la fila propia.
async fn delete_document(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    delete_own(&me, "reader_documents", &id, "El documento no es válido.").await
}

/// `DELETE /api/me/reader/annotations/{id}`.
async fn delete_annotation(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    delete_own(&me, "reader_annotations", &id, "La anotación no es válida.").await
}

async fn delete_own(me: &Me<'_>, table: &str, id: &str, message: &'static str) -> Reply {
    let id = uuid(id, message)?;
    let profile = me.profile().await?;
    let query = [
        ("id", format!("eq.{id}")),
        ("owner_id", format!("eq.{}", profile.id)),
    ];
    me.reader(Method::DELETE, table, &query, None, RETURN)
        .await?;
    Ok(private(json!({"ok": true})))
}

/// `GET /api/me/reader/state?book_id=`: posición y anotaciones propias.
async fn book_state(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<BookQuery>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    let book_id = book(&query.book_id)?;
    let profile = me.profile().await?;
    let owner = format!("eq.{}", profile.id);
    let book_filter = format!("eq.{book_id}");
    let progress_query = [
        ("select", PROGRESS_FIELDS.to_owned()),
        ("owner_id", owner.clone()),
        ("book_id", book_filter.clone()),
    ];
    let annotation_query = [
        ("select", ANNOTATION_FIELDS.to_owned()),
        ("owner_id", owner),
        ("book_id", book_filter),
        ("order", "created_at.desc".to_owned()),
    ];
    let (progress, annotations) = tokio::join!(
        me.reader(
            Method::GET,
            "reader_book_progress",
            &progress_query,
            None,
            RETURN
        ),
        me.reader(
            Method::GET,
            "reader_annotations",
            &annotation_query,
            None,
            RETURN
        ),
    );
    Ok(private(
        json!({"ok": true, "progress": first(progress?), "annotations": annotations?}),
    ))
}

/// `PUT /api/me/reader/progress`: una sola escritura tras comprobar el perfil.
async fn save_progress(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    let book_id = book(text(&body, "book_id"))?;
    let document = optional_uuid(&body, "document_id")?;
    let progress = percent(&body, "progress")?;
    let locator = locator(&body)?;
    let page = optional_page(&body, "current_page")?;
    let chapter = text(&body, "current_chapter");
    if !within(chapter, 240) {
        return Err(invalid("El capítulo es demasiado largo."));
    }
    let profile = me.profile().await?;
    profile.legacy()?;
    let row = json!({
        "owner_id": profile.id, "book_id": book_id, "document_id": document,
        "progress": progress, "locator": locator, "current_page": page,
        "current_chapter": Some(chapter).filter(|c| !c.is_empty()),
        "updated_at": now_utc_iso(),
    });
    let query = [
        ("on_conflict", "owner_id,book_id".to_owned()),
        ("select", PROGRESS_FIELDS.to_owned()),
    ];
    let rows = me
        .reader(
            Method::POST,
            "reader_book_progress",
            &query,
            Some(&row),
            UPSERT,
        )
        .await?;
    let item = first(rows).ok_or_else(|| upstream(NO_READER))?;
    Ok(private(json!({"ok": true, "item": item})))
}

/// `POST /api/me/reader/annotations`.
async fn create_annotation(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    let book_id = book(text(&body, "book_id"))?;
    let document = optional_uuid(&body, "document_id")?;
    let (quote, note) = (text(&body, "quote"), text(&body, "note"));
    if quote.is_empty() && note.is_empty() {
        return Err(invalid("Añade una frase o una nota antes de guardar."));
    }
    if !within(quote, 4000) || !within(note, 1200) {
        return Err(invalid("La anotación es demasiado larga."));
    }
    let kind = match text(&body, "kind") {
        kind @ ("highlight" | "note" | "postit" | "bookmark") => kind,
        _ => "postit",
    };
    let color = match text(&body, "color") {
        color @ ("yellow" | "pink" | "blue" | "green" | "lilac") => color,
        _ => "yellow",
    };
    let locator = locator(&body)?;
    let page = optional_page(&body, "page")?;
    let profile = me.profile().await?;
    profile.legacy()?;
    let row = json!({
        "owner_id": profile.id, "book_id": book_id, "document_id": document,
        "kind": kind, "quote": quote, "note": note, "locator": locator,
        "page": page, "color": color, "spoiler": flag(&body, "spoiler"),
    });
    let query = [("select", ANNOTATION_FIELDS.to_owned())];
    let rows = me
        .reader(
            Method::POST,
            "reader_annotations",
            &query,
            Some(&row),
            RETURN,
        )
        .await?;
    let item = first(rows).ok_or_else(|| upstream(NO_READER))?;
    Ok(private(json!({"ok": true, "item": item})))
}

/// `PUT /api/me/reader/annotations/{id}/share`: enlaza la publicación creada.
async fn share_annotation(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_READER)?;
    let id = uuid(&id, "La anotación no es válida.")?;
    let post = optional_uuid(&body, "shared_post_id")?;
    let profile = me.profile().await?;
    let query = [
        ("id", format!("eq.{id}")),
        ("owner_id", format!("eq.{}", profile.id)),
        ("select", ANNOTATION_FIELDS.to_owned()),
    ];
    let patch = json!({"shared_post_id": post});
    let rows = me
        .reader(
            Method::PATCH,
            "reader_annotations",
            &query,
            Some(&patch),
            RETURN,
        )
        .await?;
    let item = first(rows).ok_or_else(|| upstream(NO_READER))?;
    Ok(private(json!({"ok": true, "item": item})))
}

// ---------------------------------------------------------------- Lomos personales

#[derive(Deserialize)]
struct SpineQuery {
    book_id: Option<String>,
}

/// `GET /api/me/reader/spines[?book_id=]`: solo los lomos propios.
async fn spines(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<SpineQuery>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_SPINE)?;
    let book_id = query.book_id.as_deref().map(book).transpose()?;
    let profile = me.profile().await?;
    let mut filters = vec![
        ("select", SPINE_FIELDS.to_owned()),
        ("user_id", format!("eq.{}", profile.id)),
    ];
    if let Some(book_id) = book_id {
        filters.push(("book_id", format!("eq.{book_id}")));
    }
    let rows = me
        .rows(
            Method::GET,
            "user_book_spines",
            &filters,
            None,
            "Los lomos personales todavía no están disponibles.",
        )
        .await?;
    Ok(private(json!({"ok": true, "rows": rows})))
}

/// Recorte como `normalizeCrop`, con `updated_at`.
fn crop(body: &Value) -> Value {
    let value = |key, min: f64, max: f64, fallback: f64| {
        let n = body
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .map_or(fallback, |n| n.clamp(min, max));
        if n.fract() == 0.0 {
            json!(n as i64)
        } else {
            json!(n)
        }
    };
    json!({
        "crop_x": value("crop_x", 0.0, 100.0, 50.0),
        "crop_y": value("crop_y", 0.0, 100.0, 50.0),
        "crop_zoom": value("crop_zoom", 1.0, 3.0, 1.0),
        "show_text": flag(body, "show_text"),
        "updated_at": now_utc_iso(),
    })
}

/// `PUT /api/me/reader/spines`: asocia la foto ya subida a un libro.
async fn save_spine(State(catalog): Catalog, headers: HeaderMap, Json(body): Json<Value>) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_SPINE)?;
    let book_id = book(text(&body, "book_id"))?;
    let path = body
        .get("storage_path")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let profile = me.profile().await?;
    if path.len() > 512 || !own_spine(path, &profile.id, book_id) {
        return Err(invalid("La foto del lomo no es válida."));
    }
    let mut row = crop(&body);
    row["user_id"] = json!(profile.id);
    row["book_id"] = json!(book_id);
    row["storage_path"] = json!(path);
    let query = [("on_conflict", "user_id,book_id".to_owned())];
    let message = "No se pudo asociar la foto a este libro.";
    match me
        .db(
            Method::POST,
            "user_book_spines",
            &query,
            Some(&row),
            "resolution=merge-duplicates,return=minimal",
        )
        .await
    {
        Ok(Ok(_)) => Ok(private(json!({"ok": true}))),
        Err(Failure::Unauthorized) => Err(Failure::Unauthorized.into()),
        _ => Err(upstream(message)),
    }
}

/// `PATCH /api/me/reader/spines`: cambia el recorte de un lomo propio.
async fn crop_spine(State(catalog): Catalog, headers: HeaderMap, Json(body): Json<Value>) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_SPINE)?;
    let book_id = book(text(&body, "book_id"))?;
    let profile = me.profile().await?;
    let query = [
        ("user_id", format!("eq.{}", profile.id)),
        ("book_id", format!("eq.{book_id}")),
        ("select", "book_id".to_owned()),
    ];
    let rows = me
        .rows(
            Method::PATCH,
            "user_book_spines",
            &query,
            Some(&crop(&body)),
            "No se pudo guardar el recorte del lomo.",
        )
        .await?;
    if rows.is_empty() {
        return Err(
            Failure::NotFound("No se encontró el lomo personal que querías editar.").into(),
        );
    }
    Ok(private(json!({"ok": true})))
}

/// `DELETE /api/me/reader/spines?book_id=`: solo la fila; la foto ya se borró.
async fn delete_spine(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<BookQuery>,
) -> Reply {
    let me = me(&catalog, &headers, SIGN_IN_SPINE)?;
    let book_id = book(&query.book_id)?;
    let profile = me.profile().await?;
    let query = [
        ("user_id", format!("eq.{}", profile.id)),
        ("book_id", format!("eq.{book_id}")),
    ];
    me.rows(
        Method::DELETE,
        "user_book_spines",
        &query,
        None,
        "La foto se borró, pero no se pudo limpiar el registro del lomo.",
    )
    .await?;
    Ok(private(json!({"ok": true})))
}

// ---------------------------------------------------------------- Buscador de clubes

/// `cleanSearch` de `clubsApi.js`.
fn clean_search(value: &str) -> String {
    let spaced: String = value
        .trim()
        .chars()
        .map(|c| if ",%()".contains(c) { ' ' } else { c })
        .collect();
    let mut out = String::new();
    for c in spaced.chars() {
        if !c.is_whitespace() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.chars().take(80).collect()
}

/// Filtro `or` con cada patrón entrecomillado: el texto no puede salir de él.
fn search_filter(search: &str) -> String {
    let quoted = search.replace('\\', "\\\\").replace('"', "\\\"");
    let terms: Vec<String> = ["title", "author", "isbn"]
        .iter()
        .map(|column| format!("{column}.ilike.\"%{quoted}%\""))
        .collect();
    format!("({})", terms.join(","))
}

/// `GET /api/me/reader/club-books?search=`.
async fn club_books(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(query): Query<Search>,
) -> Reply {
    let (catalog, token) = visitor(&catalog, &headers)?;
    let search = clean_search(&query.search);
    let mut filters = vec![
        ("select", CLUB_BOOK_FIELDS.to_owned()),
        ("review_status", "eq.approved".to_owned()),
        ("order", "title.asc".to_owned()),
        ("limit", "12".to_owned()),
    ];
    if !search.is_empty() {
        filters.push(("or", search_filter(&search)));
    }
    let books = match request(catalog, token, Method::GET, "books", &filters, None, RETURN).await {
        Ok(Ok(books @ Value::Array(_))) => books,
        Err(Failure::Unauthorized) => return Err(Failure::Unauthorized.into()),
        _ => return Err(upstream(NO_SEARCH)),
    };
    Ok(private(json!({"ok": true, "books": books})))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11111111-1111-4111-8111-111111111111";

    #[test]
    fn only_app_activity_keys_are_accepted() {
        for good in [
            format!("post:{ID}"),
            "progress:12".into(),
            "review:7".into(),
            "status:7:reading:2026-12-20".into(),
            "status:7:completed:2026-12-20T10:00:00.5+00:00".into(),
        ] {
            assert!(activity_key(&good), "{good}");
        }
        for bad in [
            "post:1",
            "progress:",
            "review:1)",
            "status:1:paused:x",
            "otra:1",
            "status:1:reading:",
        ] {
            assert!(!activity_key(bad), "{bad}");
        }
    }

    #[test]
    fn storage_paths_match_the_web() {
        assert_eq!(slug("  ¡Libro 1! ", "book", 80, &['-']), "Libro-1");
        assert!(own_document(
            &format!("{ID}/b-1/1700000000000-ab12.pdf"),
            ID,
            "b 1",
            "pdf"
        ));
        assert!(!own_document(
            &format!("{ID}/b-1/../x.pdf"),
            ID,
            "b 1",
            "pdf"
        ));
        assert!(own_spine(&format!("{ID}/b1/spine-17.webp"), ID, "b1"));
        assert!(!own_spine(&format!("{ID}/b2/spine-17.webp"), ID, "b1"));
        assert!(own_post_image(&format!("{ID}/{ID}.jpg"), ID));
        assert!(!own_post_image(&format!("{ID}x/{ID}.jpg"), ID));
    }

    #[test]
    fn search_stays_inside_its_quotes() {
        assert_eq!(clean_search("  a,b  (c)%  "), "a b c ");
        assert_eq!(
            search_filter(r#"x"\"#),
            r#"(title.ilike."%x\"\\%",author.ilike."%x\"\\%",isbn.ilike."%x\"\\%")"#
        );
    }
}
