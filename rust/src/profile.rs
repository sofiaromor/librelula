//! Perfil lector: resumen y ajustes (`frontend/src/lib/profileApiImpl.js`).
//!
//! El resumen reúne en una respuesta las filas de todas las secciones y el JS
//! existente las normaliza. Las consultas y columnas son las de la web, con el
//! token de la sesión: RLS decide qué se ve del perfil de otra persona.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, put},
};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::{
    ApiError, CatalogClient, api_error,
    clubs_hub::{in_list, key, unique},
    session::{
        Failure, bearer_token, current_profile, delete_rows, get_json, private, safe_uuid,
        send_json, unconfigured,
    },
};

const PROFILE_FIELDS: &str = "id,legacy_id,username,display_name,friend_code,avatar,bio,cover_image,profile_visual_settings,featured_collection,featured_collection_id,featured_collection_title,is_admin,created_at";
const USER_BOOK_FIELDS: &str = "id,book_id,status,progress,score,notes,started_at,finished_at,read_count,paused_at,dropped_at,added_at";
const BOOK_FIELDS: &str =
    "id,title,author,synopsis,cover,genre,year,pages,saga_name,saga_number,created_at";
/// Libros por consulta: evita direcciones y respuestas desmesuradas.
const BOOK_CHUNK: usize = 150;
const AVATARS: [&str; 6] = [
    "images/avatar/avatar1.png",
    "images/avatar/avatar2.png",
    "images/avatar/avatar3.png",
    "images/avatar/avatar4.png",
    "images/avatar/avatar5.png",
    "images/avatar/avatar6.png",
];
const MAX_BIO: usize = 240;
const MAX_FAVORITE_BOOKS: usize = 9;
const MAX_FAVORITE_AUTHORS: usize = 10;
const MAX_FEATURED_BOOKS: usize = 6;
const MAX_LIST: usize = 500;
const MAX_ID: usize = 100;
const MAX_NAME: usize = 200;

const NO_PROFILE: &str = "No se pudo abrir este perfil lector.";
const LOAD: &str = "No se pudo cargar el perfil lector.";
const ACTIVITY: &str = "No se pudo cargar tu actividad de lectura.";
const STREAK: &str = "No se pudo cargar tu racha de lectura.";
const BOOKS: &str = "No se pudieron cargar los libros del perfil.";
const AVATAR: &str = "No se pudo guardar el icono.";
const BIO: &str = "No se pudo guardar la descripción.";
const VISUAL: &str = "No se pudieron guardar los ajustes visuales.";
const NOT_YOUR_COLLECTION: &str = "Solo puedes destacar una colección creada por ti.";
const COLLECTION: &str = "No se pudo guardar la colección destacada.";
const FAVORITE_BOOKS: &str = "No se pudieron guardar tus favoritos.";
const FAVORITE_AUTHORS: &str = "No se pudieron guardar tus autores favoritos.";
const CHECK_LIBRARY: &str = "No se pudo comprobar tu biblioteca.";
const NOT_YOUR_BOOK: &str = "Solo puedes destacar libros de tu biblioteca.";
const SHOWCASE: &str = "No se pudo guardar el expositor.";
const SHOWCASE_UPDATE: &str = "No se pudo actualizar el expositor.";
const SHOWCASE_INSERT: &str = "No se pudieron guardar los libros destacados.";

type Reply = Result<Response, ApiError>;
type Catalog = State<Option<CatalogClient>>;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
        .route("/api/profiles/{profile_id}/overview", get(overview))
        .route("/api/me/profile/overview", get(own_overview))
        .route("/api/me/profile/avatar", put(save_avatar))
        .route("/api/me/profile/bio", put(save_bio))
        .route("/api/me/profile/visual-settings", put(save_visual_settings))
        .route(
            "/api/me/profile/featured-collection",
            put(save_featured_collection),
        )
        .route("/api/me/profile/favorite-books", put(save_favorite_books))
        .route(
            "/api/me/profile/favorite-authors",
            put(save_favorite_authors),
        )
        .route("/api/me/profile/featured-books", put(save_featured_books))
}

/// Fallo con el mensaje de la operación; una sesión caducada sigue siendo 401.
fn fail(message: &'static str) -> impl Fn(Failure) -> ApiError {
    move |failure| match failure {
        Failure::Unauthorized => Failure::Unauthorized.into(),
        _ => api_error(StatusCode::INTERNAL_SERVER_ERROR, message),
    }
}

struct Session {
    catalog: CatalogClient,
    token: String,
    id: String,
    legacy_id: Option<i64>,
}

/// Identidad de la petición: siempre la del perfil de la sesión.
async fn session(
    catalog: Option<CatalogClient>,
    headers: &HeaderMap,
    message: &'static str,
) -> Result<Session, ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(headers).ok_or(Failure::Unauthorized)?;
    let profile = current_profile(&catalog, token)
        .await
        .map_err(fail(message))?
        .ok_or_else(|| api_error(StatusCode::INTERNAL_SERVER_ERROR, message))?;
    let id = key(profile.get("id")).ok_or(Failure::Unauthorized)?;
    let legacy_id = profile
        .get("legacy_id")
        .and_then(Value::as_i64)
        .filter(|id| *id != 0);
    Ok(Session {
        token: token.to_owned(),
        catalog,
        id,
        legacy_id,
    })
}

impl Session {
    async fn rows(&self, table: &str, query: &[(&str, String)]) -> Result<Vec<Value>, Failure> {
        let path = format!("/rest/v1/{table}");
        get_json(&self.catalog, &self.token, &path, query).await
    }

    /// Sección opcional: si falla se queda vacía, como en la web.
    async fn soft(&self, table: &str, query: &[(&str, String)]) -> Vec<Value> {
        self.rows(table, query).await.unwrap_or_default()
    }

    async fn insert(&self, table: &str, rows: &[Value]) -> Result<Vec<Value>, Failure> {
        send_json(
            &self.catalog,
            &self.token,
            Method::POST,
            &format!("/rest/v1/{table}"),
            &[],
            Some((&json!(rows), "return=representation")),
        )
        .await
    }

    /// Cambia columnas del propio perfil.
    async fn update_profile(&self, values: Value) -> Result<(), Failure> {
        let _: Vec<Value> = send_json(
            &self.catalog,
            &self.token,
            Method::PATCH,
            "/rest/v1/profiles",
            &[
                ("id", format!("eq.{}", self.id)),
                ("select", "id".to_owned()),
            ],
            Some((&values, "return=representation")),
        )
        .await?;
        Ok(())
    }

    /// Recuento exacto sin filas (`head: true`); un fallo cuenta como cero.
    async fn count(&self, select: &str, column: &str, id: &str) -> u64 {
        let response = self
            .catalog
            .client
            .head(format!("{}/rest/v1/user_follows", self.catalog.rest_base))
            .header("apikey", &self.catalog.publishable_key)
            .header("prefer", "count=exact")
            .bearer_auth(&self.token)
            .query(&[("select", select.to_owned()), (column, format!("eq.{id}"))])
            .send()
            .await;
        response
            .ok()
            .filter(|r| r.status().is_success())
            .and_then(|r| {
                let range = r.headers().get("content-range")?.to_str().ok()?;
                range.rsplit('/').next()?.parse().ok()
            })
            .unwrap_or(0)
    }

    async fn achievements(&self, profile_id: &str) -> Value {
        let rows = self
            .soft(
                "reading_club_member_achievements",
                &[
                    (
                        "select",
                        "id,club_id,badge_key,label,description,image_url,awarded_at".into(),
                    ),
                    ("user_id", format!("eq.{profile_id}")),
                    ("order", "awarded_at.desc".into()),
                    ("limit", "12".into()),
                ],
            )
            .await;
        let club_ids = ids(&rows, "club_id");
        let clubs = if club_ids.is_empty() {
            Vec::new()
        } else {
            self.soft(
                "reading_clubs",
                &[
                    ("select", "id,name,icon_url".into()),
                    ("id", in_list(&club_ids)),
                ],
            )
            .await
        };
        json!({"rows": rows, "clubs": clubs})
    }

    async fn collections(&self, profile_id: &str) -> Value {
        let rows = self
            .soft(
                "reader_collections",
                &[
                    (
                        "select",
                        "id,creator_id,title,description,is_curated,created_at,updated_at".into(),
                    ),
                    ("creator_id", format!("eq.{profile_id}")),
                    ("is_public", "eq.true".into()),
                    ("is_curated", "eq.false".into()),
                    ("order", "created_at.desc".into()),
                    ("limit", "30".into()),
                ],
            )
            .await;
        let collection_ids = ids(&rows, "id");
        let book_rows = if collection_ids.is_empty() {
            Vec::new()
        } else {
            self.soft(
                "reader_collection_books",
                &[
                    ("select", "collection_id,book_id,sort_order".into()),
                    ("collection_id", in_list(&collection_ids)),
                    ("order", "sort_order.asc".into()),
                ],
            )
            .await
        };
        json!({"rows": rows, "bookRows": book_rows})
    }

    async fn circle(&self, profile_id: &str) -> Value {
        let follows = self
            .soft(
                "user_follows",
                &[
                    ("select", "following_id,created_at".into()),
                    ("follower_id", format!("eq.{profile_id}")),
                    ("order", "created_at.desc".into()),
                    ("limit", "6".into()),
                ],
            )
            .await;
        let followed = ids(&follows, "following_id");
        let profiles = if followed.is_empty() {
            Vec::new()
        } else {
            self.soft(
                "profiles",
                &[
                    ("select", "id,legacy_id,username,display_name,avatar".into()),
                    ("id", in_list(&followed)),
                ],
            )
            .await
        };
        let mut readers = ids(&profiles, "legacy_id");
        readers.retain(|id| id != "0");
        let reading = if readers.is_empty() {
            Vec::new()
        } else {
            self.soft(
                "user_books",
                &[
                    (
                        "select",
                        "legacy_user_id,book_id,progress,status,started_at,added_at".into(),
                    ),
                    ("legacy_user_id", in_list(&readers)),
                    ("status", "in.(reading,rereading)".into()),
                    ("order", "started_at.desc".into()),
                ],
            )
            .await
        };
        json!({"follows": follows, "profiles": profiles, "readingRows": reading})
    }

    /// Biblioteca, racha y favoritos; sin `legacy_id` no hay nada que pedir.
    async fn library(&self, legacy_id: Option<i64>) -> Result<[Vec<Value>; 4], ApiError> {
        let Some(legacy_id) = legacy_id else {
            return Ok(Default::default());
        };
        let owner = ("legacy_user_id", format!("eq.{legacy_id}"));
        let books_query = [
            ("select", USER_BOOK_FIELDS.to_owned()),
            owner.clone(),
            ("order", "added_at.desc".to_owned()),
        ];
        let logs_query = [
            ("select", "created_at".to_owned()),
            owner.clone(),
            ("order", "created_at.asc".to_owned()),
        ];
        let favorites_query = [
            ("select", "book_id,sort_order".to_owned()),
            owner.clone(),
            ("order", "sort_order.asc".to_owned()),
        ];
        let authors_query = [
            ("select", "author_name,sort_order".to_owned()),
            owner,
            ("order", "sort_order.asc".to_owned()),
        ];
        let (books, logs, favorites, authors) = tokio::join!(
            self.rows("user_books", &books_query),
            self.rows("reading_progress_log", &logs_query),
            self.soft("profile_favorite_books", &favorites_query),
            self.soft("profile_favorite_authors", &authors_query),
        );
        Ok([
            books.map_err(fail(ACTIVITY))?,
            logs.map_err(fail(STREAK))?,
            favorites,
            authors,
        ])
    }

    /// Todos los libros de la respuesta, por bloques en paralelo.
    async fn books(&self, book_ids: &[String]) -> Result<Vec<Value>, ApiError> {
        let mut tasks = JoinSet::new();
        for chunk in book_ids.chunks(BOOK_CHUNK) {
            let (catalog, token) = (self.catalog.clone(), self.token.clone());
            let query = [("select", BOOK_FIELDS.to_owned()), ("id", in_list(chunk))];
            tasks.spawn(async move {
                get_json::<Vec<Value>>(&catalog, &token, "/rest/v1/books", &query).await
            });
        }
        let mut books = Vec::new();
        while let Some(result) = tasks.join_next().await {
            let rows = result
                .unwrap_or(Err(Failure::Upstream))
                .map_err(fail(BOOKS))?;
            books.extend(rows);
        }
        Ok(books)
    }
}

fn ids(rows: &[Value], field: &str) -> Vec<String> {
    unique(rows.iter().map(|row| key(row.get(field))))
}

fn legacy(profile: &Value) -> Option<i64> {
    profile
        .get("legacy_id")
        .and_then(Value::as_i64)
        .filter(|id| *id != 0)
}

/// Resumen de la persona indicada o, sin ella, de la propia.
async fn build_overview(me: Session, other: Option<String>) -> Reply {
    let own = other.as_ref().is_none_or(|id| *id == me.id);
    let target = other.unwrap_or_else(|| me.id.clone());
    let query = [
        ("select", PROFILE_FIELDS.to_owned()),
        ("id", format!("eq.{target}")),
    ];
    // Perfil ajeno que no se puede leer: el mismo 404 que la web.
    let missing = || {
        if own {
            api_error(StatusCode::INTERNAL_SERVER_ERROR, LOAD)
        } else {
            api_error(StatusCode::NOT_FOUND, NO_PROFILE)
        }
    };
    let profile = me
        .rows("profiles", &query)
        .await
        .map_err(|_| missing())?
        .into_iter()
        .find(|row| key(row.get("id")).as_deref() == Some(target.as_str()))
        .ok_or_else(missing)?;

    let (followers, following, circle, achievements, collections, library) = tokio::join!(
        me.count("follower_id", "following_id", &target),
        me.count("following_id", "follower_id", &target),
        me.circle(&target),
        me.achievements(&target),
        me.collections(&target),
        me.library(legacy(&profile)),
    );
    let [user_books, logs, favorites, authors] = library?;

    let collection_books = collections["bookRows"].as_array().into_iter().flatten();
    let circle_books = circle["readingRows"].as_array().into_iter().flatten();
    let book_ids = unique(
        user_books
            .iter()
            .chain(&favorites)
            .chain(collection_books)
            .chain(circle_books)
            .map(|row| key(row.get("book_id"))),
    );
    let books = me.books(&book_ids).await?;

    Ok(private(json!({
        "ok": true,
        "viewer_id": me.id,
        "profile": profile,
        "social": {"followers": followers, "following": following},
        "circle": circle,
        "achievements": achievements,
        "collections": collections,
        "userBooks": user_books,
        "progressLogs": logs,
        "favoriteRows": favorites,
        "authorRows": authors,
        "books": books,
    })))
}

/// `GET /api/me/profile/overview`.
pub async fn own_overview(State(catalog): Catalog, headers: HeaderMap) -> Reply {
    let me = session(catalog, &headers, LOAD).await?;
    build_overview(me, None).await
}

/// `GET /api/profiles/{profile_id}/overview`.
pub async fn overview(
    State(catalog): Catalog,
    Path(profile_id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    signed_in(&catalog, &headers)?;
    if !safe_uuid(&profile_id) {
        return Err(Failure::NotFound(NO_PROFILE).into());
    }
    let me = session(catalog, &headers, LOAD).await?;
    build_overview(me, Some(profile_id)).await
}

/// `String(value || "").trim()` para textos y números.
fn clean(value: &Value) -> String {
    match value {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) if n.as_f64() != Some(0.0) => n.to_string(),
        _ => String::new(),
    }
}

/// Lista sin vacíos ni repetidos, validada entera antes de escribir nada.
fn list(
    body: &Value,
    field: &str,
    max_items: usize,
    max_len: usize,
    message: &'static str,
) -> Result<Vec<String>, Failure> {
    let values = body
        .get(field)
        .and_then(Value::as_array)
        .filter(|values| {
            values.len() <= MAX_LIST && values.iter().all(|v| v.is_string() || v.is_number())
        })
        .ok_or(Failure::Invalid(message))?;
    let mut items = unique(
        values
            .iter()
            .map(|v| Some(clean(v)).filter(|s| !s.is_empty())),
    );
    items.truncate(max_items);
    let valid = items
        .iter()
        .all(|v| v.chars().count() <= max_len && !v.chars().any(char::is_control));
    valid.then_some(items).ok_or(Failure::Invalid(message))
}

/// Sin sesión no se mira siquiera la entrada.
fn signed_in(catalog: &Option<CatalogClient>, headers: &HeaderMap) -> Result<(), ApiError> {
    catalog.as_ref().ok_or_else(unconfigured)?;
    bearer_token(headers).ok_or(Failure::Unauthorized)?;
    Ok(())
}

fn saved(me: &Session, value: Value) -> Reply {
    Ok(private(
        json!({"ok": true, "profile_id": me.id, "value": value}),
    ))
}

async fn save_column(me: Session, column: &str, value: Value, message: &'static str) -> Reply {
    let mut values = serde_json::Map::new();
    values.insert(column.to_owned(), value.clone());
    me.update_profile(Value::Object(values))
        .await
        .map_err(fail(message))?;
    saved(&me, value)
}

/// `PUT /api/me/profile/avatar`.
pub async fn save_avatar(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    signed_in(&catalog, &headers)?;
    let avatar = clean(&body["avatar"]);
    if !AVATARS.contains(&avatar.as_str()) {
        return Err(Failure::Invalid("Ese icono no está disponible.").into());
    }
    let me = session(catalog, &headers, AVATAR).await?;
    save_column(me, "avatar", json!(avatar), AVATAR).await
}

/// Como `slice(0, 240)` (unidades UTF-16), sin partir un carácter.
fn short_bio(value: &str) -> String {
    let mut units = 0;
    value
        .trim()
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= MAX_BIO
        })
        .collect()
}

/// `PUT /api/me/profile/bio`.
pub async fn save_bio(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    signed_in(&catalog, &headers)?;
    let value = json!(short_bio(
        body["bio"].as_str().ok_or(Failure::Invalid(BIO))?
    ));
    let me = session(catalog, &headers, BIO).await?;
    save_column(me, "bio", value, BIO).await
}

/// Mismos límites que `normalizeProfileVisualSettings`.
fn visual_settings(value: &Value) -> Value {
    let setting = |field: &str, fallback: i64, min: f64, max: f64| {
        value[field]
            .as_f64()
            .map_or(fallback, |n| (n + 0.5).floor().clamp(min, max) as i64)
    };
    let mut settings = json!({
        "avatarScale": setting("avatarScale", 100, 100.0, 160.0),
        "avatarX": setting("avatarX", 0, -20.0, 20.0),
        "avatarY": setting("avatarY", 0, -20.0, 20.0),
        "coverScale": setting("coverScale", 100, 100.0, 140.0),
        "coverX": setting("coverX", 50, 0.0, 100.0),
        "coverY": setting("coverY", 50, 0.0, 100.0),
    });
    let showcase = showcase(&value["showcase"]);
    if !showcase.is_empty() {
        settings["showcase"] = json!(showcase);
    }
    settings
}

/// Logros expuestos en el perfil. Mismos límites que `normalizeShowcase`.
fn showcase(value: &Value) -> Vec<&str> {
    let valid = |id: &str| match id.strip_prefix("club:") {
        Some(number) => {
            (1..=18).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit())
        }
        None => (2..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase()),
    };
    let mut ids = Vec::new();
    for id in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if ids.len() < 5 && valid(id) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// `PUT /api/me/profile/visual-settings`.
pub async fn save_visual_settings(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    signed_in(&catalog, &headers)?;
    if !body["settings"].is_object() {
        return Err(Failure::Invalid(VISUAL).into());
    }
    let value = visual_settings(&body["settings"]);
    let me = session(catalog, &headers, VISUAL).await?;
    save_column(me, "profile_visual_settings", value, VISUAL).await
}

/// `PUT /api/me/profile/featured-collection`; vacío vuelve a «favoritos».
pub async fn save_featured_collection(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    signed_in(&catalog, &headers)?;
    let id = clean(&body["collection_id"]);
    if !id.is_empty() && !safe_uuid(&id) {
        return Err(Failure::Invalid(NOT_YOUR_COLLECTION).into());
    }
    let me = session(catalog, &headers, COLLECTION).await?;
    let collection = if id.is_empty() {
        None
    } else {
        let query = [
            ("select", "id,title".to_owned()),
            ("id", format!("eq.{id}")),
            ("creator_id", format!("eq.{}", me.id)),
            ("is_public", "eq.true".to_owned()),
            ("is_curated", "eq.false".to_owned()),
        ];
        let found = me.soft("reader_collections", &query).await;
        Some(
            found
                .into_iter()
                .next()
                .ok_or(Failure::Invalid(NOT_YOUR_COLLECTION))?,
        )
    };
    let collection_id = collection.as_ref().map(|c| c["id"].clone());
    let title = collection.as_ref().and_then(|c| c["title"].as_str());
    me.update_profile(json!({
        "featured_collection_id": collection_id,
        "featured_collection": if collection.is_some() { "custom" } else { "favorites" },
        "featured_collection_title": title.unwrap_or(""),
    }))
    .await
    .map_err(fail(COLLECTION))?;
    saved(&me, collection_id.unwrap_or_else(|| json!("")))
}

/// Borra las filas del dueño e inserta las nuevas; si la inserción falla,
/// intenta dejar las anteriores y devuelve el error.
async fn replace_rows(
    me: &Session,
    table: &str,
    owner: (&str, String),
    rows: Vec<Value>,
    delete_message: &'static str,
    insert_message: &'static str,
) -> Result<(), ApiError> {
    let path = format!("/rest/v1/{table}");
    let filter = [(owner.0, format!("eq.{}", owner.1))];
    let mut previous = delete_rows(&me.catalog, &me.token, &path, &filter)
        .await
        .map_err(fail(delete_message))?;
    if rows.is_empty() {
        return Ok(());
    }
    let Err(failure) = me.insert(table, &rows).await else {
        return Ok(());
    };
    if !previous.is_empty() {
        // Por si la inserción llegó a aplicarse aunque fallara la respuesta.
        let _ = delete_rows(&me.catalog, &me.token, &path, &filter).await;
        for row in previous.iter_mut().filter_map(Value::as_object_mut) {
            // La identidad la vuelve a asignar la base de datos.
            row.remove("id");
        }
        let _ = me.insert(table, &previous).await;
    }
    Err(fail(insert_message)(failure))
}

/// `PUT /api/me/profile/favorite-books`.
pub async fn save_favorite_books(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    signed_in(&catalog, &headers)?;
    let book_ids = list(
        &body,
        "book_ids",
        MAX_FAVORITE_BOOKS,
        MAX_ID,
        FAVORITE_BOOKS,
    )?;
    let me = session(catalog, &headers, FAVORITE_BOOKS).await?;
    let legacy_id = me
        .legacy_id
        .ok_or(Failure::Invalid("No se pudo abrir tu biblioteca."))?;
    if !book_ids.is_empty() {
        // Un libro inexistente haría fallar la inserción después de borrar.
        let query = [("select", "id".to_owned()), ("id", in_list(&book_ids))];
        let found = me
            .rows("books", &query)
            .await
            .map_err(fail(FAVORITE_BOOKS))?;
        let found = ids(&found, "id");
        if book_ids.iter().any(|id| !found.contains(id)) {
            return Err(Failure::Invalid(FAVORITE_BOOKS).into());
        }
    }
    let rows = book_ids
        .iter()
        .enumerate()
        .map(|(order, id)| json!({"legacy_user_id": legacy_id, "book_id": id, "sort_order": order}))
        .collect();
    let owner = ("legacy_user_id", legacy_id.to_string());
    let table = "profile_favorite_books";
    replace_rows(&me, table, owner, rows, FAVORITE_BOOKS, FAVORITE_BOOKS).await?;
    saved(&me, json!(book_ids))
}

/// `PUT /api/me/profile/favorite-authors`.
pub async fn save_favorite_authors(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    signed_in(&catalog, &headers)?;
    let names = list(
        &body,
        "author_names",
        MAX_FAVORITE_AUTHORS,
        MAX_NAME,
        FAVORITE_AUTHORS,
    )?;
    let me = session(catalog, &headers, FAVORITE_AUTHORS).await?;
    let legacy_id = me
        .legacy_id
        .ok_or(Failure::Invalid("No se pudo abrir tu perfil."))?;
    let rows = names
        .iter()
        .enumerate()
        .map(|(order, name)| {
            json!({"legacy_user_id": legacy_id, "author_name": name, "sort_order": order})
        })
        .collect();
    let owner = ("legacy_user_id", legacy_id.to_string());
    let table = "profile_favorite_authors";
    replace_rows(&me, table, owner, rows, FAVORITE_AUTHORS, FAVORITE_AUTHORS).await?;
    saved(&me, json!(names))
}

/// `PUT /api/me/profile/featured-books`: solo libros de la propia biblioteca.
pub async fn save_featured_books(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    signed_in(&catalog, &headers)?;
    let book_ids = list(
        &body,
        "book_ids",
        MAX_FEATURED_BOOKS,
        MAX_ID,
        SHOWCASE_INSERT,
    )?;
    let me = session(catalog, &headers, SHOWCASE).await?;
    if !book_ids.is_empty() {
        let legacy_id = me
            .legacy_id
            .ok_or_else(|| api_error(StatusCode::INTERNAL_SERVER_ERROR, CHECK_LIBRARY))?;
        let query = [
            ("select", "book_id".to_owned()),
            ("legacy_user_id", format!("eq.{legacy_id}")),
            ("book_id", in_list(&book_ids)),
        ];
        let rows = me
            .rows("user_books", &query)
            .await
            .map_err(fail(CHECK_LIBRARY))?;
        let owned = ids(&rows, "book_id");
        if book_ids.iter().any(|id| !owned.contains(id)) {
            return Err(Failure::Invalid(NOT_YOUR_BOOK).into());
        }
    }
    me.update_profile(json!({"featured_collection": "custom"}))
        .await
        .map_err(fail(SHOWCASE))?;
    let rows = book_ids
        .iter()
        .enumerate()
        .map(|(order, id)| json!({"profile_id": me.id, "book_id": id, "sort_order": order}))
        .collect();
    let owner = ("profile_id", me.id.clone());
    let table = "profile_featured_books";
    replace_rows(&me, table, owner, rows, SHOWCASE_UPDATE, SHOWCASE_INSERT).await?;
    saved(&me, json!(book_ids))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_bio_are_limited_like_the_web() {
        let value = visual_settings(&json!({"avatarScale": 999, "avatarX": -2.5, "coverX": "9"}));
        assert_eq!(value["avatarScale"], 160);
        assert_eq!(value["avatarX"], -2);
        assert_eq!(value["coverX"], 50);
        assert!(value.get("showcase").is_none());
        assert_eq!(short_bio(&"a".repeat(300)).len(), 240);
        // Un emoji ocupa dos unidades y no se parte.
        let almost = "a".repeat(239);
        assert_eq!(short_bio(&format!("{almost}😀")), almost);
    }

    #[test]
    fn showcase_keeps_five_valid_achievements() {
        let value = visual_settings(&json!({"showcase": [
            "gato", "gato", 7, "<b>", "Luna", "club:", "club:1x", "club:12", "te", "faro", "buho", "rosa"
        ]}));
        assert_eq!(
            value["showcase"],
            json!(["gato", "club:12", "te", "faro", "buho"])
        );
        assert!(
            visual_settings(&json!({"showcase": "gato"}))
                .get("showcase")
                .is_none()
        );
    }
}
