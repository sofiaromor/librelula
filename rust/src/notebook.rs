//! Post-its, mis reseñas y propuestas de libros.
//!
//! Reproduce `bookPostitsApi.js`, `myReviewsApi.js`, `myBookProposalsApi.js` y
//! `bookModerationApi.js`. Todo va con el token de la sesión (RLS decide); las
//! filas se devuelven sin normalizar porque lo sigue haciendo el JavaScript.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{delete, get, put},
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ApiError, CatalogClient, api_error,
    club_writes::{text, too_long},
    clubs_hub::in_list,
    library_writes::{js_number, now_utc_iso},
    session::{
        Failure, bearer_token, current_profile, delete_rows, get_json, private, send_json,
        unconfigured,
    },
};

const POSTITS: &str = "/rest/v1/book_postits";
const BOOKS: &str = "/rest/v1/books";
const POSTIT_FIELDS: &str = "id,book_id,quote,page,color,created_at";
const REVIEW_FIELDS: &str =
    "id,book_id,status,progress,score,notes,started_at,finished_at,paused_at,dropped_at,read_count";
const BOOK_FIELDS: &str = "id,title,author,synopsis,cover,genre,year,pages,publisher,language,isbn,saga_name,saga_number,saga_key,hero_color,pdf_file,epub_file,created_at";
const PROPOSAL_FIELDS: &str =
    "id,title,author,cover,year,review_status,moderation_note,created_at,provider,source_id";
const COLORS: [&str; 5] = ["yellow", "pink", "blue", "green", "purple"];
/// El `maxLength` del formulario de post-its.
const MAX_QUOTE: usize = 1200;
const MAX_NOTE: usize = 2000;
/// Libros por consulta: acota la URL y el tamaño de cada respuesta.
const BOOK_CHUNK: usize = 200;
const RETURN: &str = "return=representation";

type Reply = Result<Response, ApiError>;
type Catalog = State<Option<CatalogClient>>;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
        .route("/api/notebook/postits", get(postits).post(create_postit))
        .route("/api/notebook/postits/{id}", delete(delete_postit))
        .route("/api/notebook/reviews", get(my_reviews))
        .route("/api/notebook/proposals", get(my_proposals))
        .route("/api/notebook/moderation", get(pending))
        .route("/api/notebook/moderation/{book_id}/approve", put(approve))
        .route("/api/notebook/moderation/{book_id}/reject", put(reject))
}

/// Cualquier fallo de Supabase se cuenta con el mensaje de la función original.
fn failed(message: &'static str) -> impl Fn(Failure) -> ApiError {
    move |_| api_error(StatusCode::BAD_GATEWAY, message)
}

fn connect(
    catalog: Option<CatalogClient>,
    headers: &HeaderMap,
) -> Result<(CatalogClient, &str), ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(headers).ok_or(Failure::Unauthorized)?;
    Ok((catalog, token))
}

/// Perfil de la sesión; una sesión caducada sigue siendo 401.
async fn profile_of(
    catalog: &CatalogClient,
    token: &str,
    message: &'static str,
) -> Result<Option<Value>, ApiError> {
    current_profile(catalog, token)
        .await
        .map_err(|error| match error {
            Failure::Unauthorized => error.into(),
            _ => failed(message)(error),
        })
}

/// `legacy_id` de la sesión. Sin perfil es un error, como `.single()`.
async fn legacy_id(catalog: &CatalogClient, token: &str) -> Result<Option<i64>, ApiError> {
    const MESSAGE: &str = "No se pudo cargar tu perfil.";
    let profile = profile_of(catalog, token, MESSAGE)
        .await?
        .ok_or_else(|| failed(MESSAGE)(Failure::Upstream))?;
    Ok(profile
        .get("legacy_id")
        .and_then(Value::as_i64)
        .filter(|id| *id != 0))
}

fn book_id(raw: &str) -> Result<&str, Failure> {
    let id = raw.trim();
    if id.is_empty() || id.len() > 200 || id.chars().any(char::is_control) {
        return Err(Failure::Invalid("No se ha indicado el libro."));
    }
    Ok(id)
}

#[derive(Deserialize)]
pub struct PostitQuery {
    #[serde(default)]
    book_id: String,
}

/// `GET /api/notebook/postits?book_id=`.
async fn postits(
    State(catalog): Catalog,
    Query(query): Query<PostitQuery>,
    headers: HeaderMap,
) -> Reply {
    let (catalog, token) = connect(catalog, &headers)?;
    let book = book_id(&query.book_id)?;
    let Some(owner) = legacy_id(&catalog, token).await? else {
        return Ok(private(json!({"authenticated": false, "postits": []})));
    };
    let rows: Vec<Value> = get_json(
        &catalog,
        token,
        POSTITS,
        &[
            ("select", POSTIT_FIELDS.to_owned()),
            ("legacy_user_id", format!("eq.{owner}")),
            ("book_id", format!("eq.{book}")),
            ("order", "created_at.asc,id.asc".to_owned()),
        ],
    )
    .await
    .map_err(failed("No se pudieron cargar tus post-its."))?;
    Ok(private(json!({"authenticated": true, "postits": rows})))
}

/// `cleanPage`: entero positivo o nada.
fn page(value: Option<&Value>) -> Option<i64> {
    let number = js_number(value);
    (number.fract() == 0.0 && number >= 1.0).then_some(number as i64)
}

/// `POST /api/notebook/postits`.
async fn create_postit(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    const MESSAGE: &str = "No se pudo guardar el post-it.";
    let (catalog, token) = connect(catalog, &headers)?;
    let book = book_id(text(&body, "book_id"))?;
    let quote = text(&body, "quote");
    if quote.is_empty() {
        return Err(Failure::Invalid("Escribe una frase antes de añadir el post-it.").into());
    }
    if too_long(quote, MAX_QUOTE) {
        return Err(Failure::Invalid("Hay un texto demasiado largo.").into());
    }
    let color = Some(text(&body, "color"))
        .filter(|color| COLORS.contains(color))
        .unwrap_or("yellow");
    let owner = legacy_id(&catalog, token)
        .await?
        .ok_or(Failure::Unauthorized)?;
    let row = json!({
        "legacy_user_id": owner,
        "book_id": book,
        "quote": quote,
        "page": page(body.get("page")),
        "color": color,
    });
    let rows: Vec<Value> = send_json(
        &catalog,
        token,
        Method::POST,
        POSTITS,
        &[("select", POSTIT_FIELDS.to_owned())],
        Some((&row, RETURN)),
    )
    .await
    .map_err(failed(MESSAGE))?;
    let postit = rows
        .into_iter()
        .next()
        .ok_or_else(|| failed(MESSAGE)(Failure::Upstream))?;
    Ok(private(json!({"authenticated": true, "postit": postit})))
}

/// `DELETE /api/notebook/postits/{id}`: solo de la persona dueña.
async fn delete_postit(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let (catalog, token) = connect(catalog, &headers)?;
    let id = id
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or(Failure::Invalid("No se ha indicado el post-it."))?;
    let owner = legacy_id(&catalog, token)
        .await?
        .ok_or(Failure::Unauthorized)?;
    let query = [
        ("legacy_user_id", format!("eq.{owner}")),
        ("id", format!("eq.{id}")),
    ];
    delete_rows(&catalog, token, POSTITS, &query)
        .await
        .map_err(failed("No se pudo eliminar el post-it."))?;
    Ok(private(
        json!({"authenticated": true, "deleted": true, "id": id}),
    ))
}

/// Filas que la web considera reseña: puntuación de 1 a 5 o notas.
fn is_review(row: &Value) -> bool {
    (1.0..=5.0).contains(&js_number(row.get("score"))) || !text(row, "notes").is_empty()
}

/// `GET /api/notebook/reviews`: filas propias y sus libros, sin normalizar.
async fn my_reviews(State(catalog): Catalog, headers: HeaderMap) -> Reply {
    const MESSAGE: &str = "No se pudieron cargar tus reseñas.";
    let (catalog, token) = connect(catalog, &headers)?;
    let profile = profile_of(&catalog, token, MESSAGE)
        .await?
        .ok_or_else(|| failed(MESSAGE)(Failure::Upstream))?;
    let Some(owner) = profile
        .get("legacy_id")
        .and_then(Value::as_i64)
        .filter(|id| *id != 0)
    else {
        return Ok(private(
            json!({"authenticated": false, "rows": [], "books": []}),
        ));
    };
    let mut rows: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/user_books",
        &[
            ("select", REVIEW_FIELDS.to_owned()),
            ("legacy_user_id", format!("eq.{owner}")),
            ("order", "id.desc".to_owned()),
        ],
    )
    .await
    .map_err(failed(MESSAGE))?;
    rows.retain(is_review);
    let mut ids: Vec<String> = rows
        .iter()
        .filter_map(|row| match row.get("book_id")? {
            Value::String(id) => Some(id.clone()),
            Value::Number(id) => Some(id.to_string()),
            _ => None,
        })
        .filter(|id| !id.is_empty())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let mut books: Vec<Value> = Vec::new();
    for chunk in ids.chunks(BOOK_CHUNK) {
        let found: Vec<Value> = get_json(
            &catalog,
            token,
            BOOKS,
            &[("select", BOOK_FIELDS.to_owned()), ("id", in_list(chunk))],
        )
        .await
        .map_err(failed("No se pudieron cargar los libros de tus reseñas."))?;
        books.extend(found);
    }
    Ok(private(
        json!({"authenticated": true, "rows": rows, "books": books}),
    ))
}

/// `GET /api/notebook/proposals`: mis propuestas pendientes o rechazadas.
async fn my_proposals(State(catalog): Catalog, headers: HeaderMap) -> Reply {
    const MESSAGE: &str = "No se pudieron cargar tus propuestas.";
    let (catalog, token) = connect(catalog, &headers)?;
    let profile = profile_of(&catalog, token, MESSAGE).await?;
    let Some(user) = profile
        .as_ref()
        .and_then(|profile| profile.get("id"))
        .and_then(Value::as_str)
    else {
        return Ok(private(json!({"ok": true, "items": []})));
    };
    let rows: Vec<Value> = get_json(
        &catalog,
        token,
        BOOKS,
        &[
            ("select", PROPOSAL_FIELDS.to_owned()),
            ("created_by", format!("eq.{user}")),
            ("review_status", "in.(pending,rejected)".to_owned()),
            ("order", "created_at.desc".to_owned()),
        ],
    )
    .await
    .map_err(failed(MESSAGE))?;
    Ok(private(json!({"ok": true, "items": rows})))
}

/// Id de la administradora; 403 antes de consultar o escribir libros.
async fn admin(
    catalog: &CatalogClient,
    token: &str,
    message: &'static str,
) -> Result<String, ApiError> {
    let profile = profile_of(catalog, token, message).await?;
    profile
        .as_ref()
        .filter(|profile| profile.get("is_admin") == Some(&Value::Bool(true)))
        .and_then(|profile| profile.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            Failure::Forbidden("Solo una administradora puede revisar propuestas.").into()
        })
}

/// `GET /api/notebook/moderation`: propuestas pendientes.
async fn pending(State(catalog): Catalog, headers: HeaderMap) -> Reply {
    const MESSAGE: &str = "No se pudieron cargar las propuestas.";
    let (catalog, token) = connect(catalog, &headers)?;
    admin(&catalog, token, MESSAGE).await?;
    let rows: Vec<Value> = get_json(
        &catalog,
        token,
        BOOKS,
        &[
            ("select", "*".to_owned()),
            ("review_status", "eq.pending".to_owned()),
            ("order", "created_at.desc".to_owned()),
        ],
    )
    .await
    .map_err(failed(MESSAGE))?;
    Ok(private(json!({"ok": true, "items": rows})))
}

/// Cambia una propuesta que siga pendiente: así no se modera dos veces.
async fn moderate(
    catalog: &CatalogClient,
    token: &str,
    book: &str,
    patch: Value,
    message: &'static str,
) -> Reply {
    let rows: Vec<Value> = send_json(
        catalog,
        token,
        Method::PATCH,
        BOOKS,
        &[
            ("select", "*".to_owned()),
            ("id", format!("eq.{book}")),
            ("review_status", "eq.pending".to_owned()),
        ],
        Some((&patch, RETURN)),
    )
    .await
    .map_err(failed(message))?;
    let item = rows.into_iter().next().ok_or(Failure::NotFound(message))?;
    Ok(private(json!({"ok": true, "item": item})))
}

/// `PUT /api/notebook/moderation/{book_id}/approve`.
async fn approve(State(catalog): Catalog, Path(id): Path<String>, headers: HeaderMap) -> Reply {
    const MESSAGE: &str = "No se pudo aprobar la propuesta.";
    let (catalog, token) = connect(catalog, &headers)?;
    let book = book_id(&id)?;
    let user = admin(&catalog, token, MESSAGE).await?;
    let patch = json!({
        "review_status": "approved",
        "approved_by": user,
        "approved_at": now_utc_iso(),
        "rejected_at": null,
        "moderation_note": null,
    });
    moderate(&catalog, token, book, patch, MESSAGE).await
}

/// `PUT /api/notebook/moderation/{book_id}/reject` con `{ "note": "" }`.
async fn reject(
    State(catalog): Catalog,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    const MESSAGE: &str = "No se pudo rechazar la propuesta.";
    let (catalog, token) = connect(catalog, &headers)?;
    let book = book_id(&id)?;
    let note = text(&body, "note");
    if too_long(note, MAX_NOTE) {
        return Err(Failure::Invalid("Hay un texto demasiado largo.").into());
    }
    let note = if note.is_empty() {
        "Propuesta rechazada por moderación."
    } else {
        note
    };
    admin(&catalog, token, MESSAGE).await?;
    let patch = json!({
        "review_status": "rejected",
        "rejected_at": now_utc_iso(),
        "moderation_note": note,
    });
    moderate(&catalog, token, book, patch, MESSAGE).await
}
