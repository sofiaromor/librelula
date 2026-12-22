//! Acciones de una socia en sus clubes: unirse, salir, avance y conversación.
//!
//! Reproduce las escrituras de `frontend/src/lib/clubsApi.js`. Las reglas
//! (códigos de invitación, permisos, capítulos abiertos) siguen en las
//! funciones SQL y en RLS: aquí solo se valida la entrada y se reenvía con el
//! token de la sesión. De los errores de Supabase solo se muestran los mensajes
//! conocidos de `MESSAGES`; cualquier otro detalle se queda en el servidor.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use reqwest::Method;
use serde_json::{Value, json};

use crate::{
    ApiError, CatalogClient,
    library_writes::js_number,
    session::{Failure, bearer_token, current_profile, private, unconfigured},
};

const MAX_BYTES: usize = 100_000;
const MAX_CONTENT: usize = 2000;
const MAX_QUOTE: usize = 500;
const MAX_INVITE: usize = 64;
/// Tope holgado: evita desbordar los `integer` de la base de datos.
const MAX_COUNT: f64 = 100_000.0;

type Reply = Result<Response, ApiError>;

/// `raise exception` de las funciones SQL de clubes y su código HTTP.
const MESSAGES: &[(&str, StatusCode)] = &[
    (
        "Solo la creadora puede cerrar una lectura.",
        StatusCode::FORBIDDEN,
    ),
    (
        "Solo la creadora o una moderadora puede empezar la nueva lectura.",
        StatusCode::FORBIDDEN,
    ),
    (
        "El club no tiene una lectura activa.",
        StatusCode::BAD_REQUEST,
    ),
    (
        "El club ya tiene una lectura activa.",
        StatusCode::BAD_REQUEST,
    ),
    (
        "Elige un libro distinto para la siguiente lectura.",
        StatusCode::BAD_REQUEST,
    ),
    (
        "El siguiente libro no existe en el catálogo.",
        StatusCode::BAD_REQUEST,
    ),
    (
        "Elige un libro válido del catálogo.",
        StatusCode::BAD_REQUEST,
    ),
    ("Debes iniciar sesión.", StatusCode::UNAUTHORIZED),
    (
        "Debes iniciar sesión para unirte a un club.",
        StatusCode::UNAUTHORIZED,
    ),
    (
        "Debes iniciar sesión para usar una invitación.",
        StatusCode::UNAUTHORIZED,
    ),
    ("El club no existe.", StatusCode::NOT_FOUND),
    ("El mensaje no existe.", StatusCode::NOT_FOUND),
    (
        "El código de invitación no es válido.",
        StatusCode::BAD_REQUEST,
    ),
    ("El club no tiene un libro activo.", StatusCode::BAD_REQUEST),
    (
        "La persona creadora no puede abandonar el club sin transferirlo.",
        StatusCode::BAD_REQUEST,
    ),
    ("No perteneces a este club.", StatusCode::FORBIDDEN),
    (
        "No tienes permisos para moderar este mensaje.",
        StatusCode::FORBIDDEN,
    ),
    (
        "Solo la creadora puede gestionar moderadoras.",
        StatusCode::FORBIDDEN,
    ),
    (
        "La creadora conserva siempre su rol.",
        StatusCode::BAD_REQUEST,
    ),
    ("La persona no pertenece al club.", StatusCode::NOT_FOUND),
    (
        "No tienes permisos para retirar miembros.",
        StatusCode::FORBIDDEN,
    ),
    (
        "La creadora no puede ser expulsada del club.",
        StatusCode::BAD_REQUEST,
    ),
    (
        "Solo la creadora puede retirar a otra moderadora.",
        StatusCode::FORBIDDEN,
    ),
    (
        "Solo la creadora puede eliminar el club.",
        StatusCode::FORBIDDEN,
    ),
    (
        "No tienes permisos para editar este club.",
        StatusCode::FORBIDDEN,
    ),
    (
        "No tienes permisos para editar los capítulos.",
        StatusCode::FORBIDDEN,
    ),
    (
        "No tienes permisos para gestionar el plan de lectura.",
        StatusCode::FORBIDDEN,
    ),
    (
        "No tienes permisos para conceder marcapáginas.",
        StatusCode::FORBIDDEN,
    ),
    ("El marcapáginas no existe.", StatusCode::NOT_FOUND),
    (
        "No tienes permisos para retirar este marcapáginas.",
        StatusCode::FORBIDDEN,
    ),
];

pub(crate) fn failure(body: &Value) -> Failure {
    let field = |key| body.get(key).and_then(Value::as_str).unwrap_or_default();
    match field("code") {
        "42501" => Failure::Forbidden("No tienes permiso para hacer esto en el club."),
        "22007" | "22008" => Failure::Invalid("La fecha no es válida."),
        "23514" => Failure::Invalid("Hay un dato que el club no admite."),
        "P0001" => MESSAGES
            .iter()
            .find(|(message, _)| *message == field("message"))
            .map_or(Failure::Upstream, |(message, status)| match *status {
                StatusCode::UNAUTHORIZED => Failure::Unauthorized,
                StatusCode::NOT_FOUND => Failure::NotFound(message),
                StatusCode::FORBIDDEN => Failure::Forbidden(message),
                _ => Failure::Invalid(message),
            }),
        _ => Failure::Upstream,
    }
}

/// Petición en nombre de la sesión. `Ok(Err(..))` conserva el error de
/// PostgREST para quien necesite distinguirlo. Un 204 sin cuerpo es `null`.
pub(crate) async fn send(
    catalog: &CatalogClient,
    token: &str,
    method: Method,
    path: &str,
    query: &[(&str, String)],
    body: Option<&Value>,
) -> Result<Result<Value, Value>, Failure> {
    let mut request = catalog
        .client
        .request(method, format!("{}{path}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .header("prefer", "return=representation")
        .bearer_auth(token)
        .query(query);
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

pub(crate) async fn rpc(
    catalog: &CatalogClient,
    token: &str,
    name: &str,
    body: Value,
) -> Result<Value, Failure> {
    let path = format!("/rest/v1/rpc/{name}");
    send(catalog, token, Method::POST, &path, &[], Some(&body))
        .await?
        .map_err(|error| failure(&error))
}

pub(crate) fn parse_id(id: &str, message: &'static str) -> Result<i64, Failure> {
    id.parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or(Failure::Invalid(message))
}

pub(crate) fn club(id: &str) -> Result<i64, Failure> {
    parse_id(id, "El club no es válido.")
}

fn post(id: &str) -> Result<i64, Failure> {
    parse_id(id, "El mensaje no es válido.")
}

/// `Math.max(min, Number.parseInt(value, 10) || min)` con un tope.
pub(crate) fn count(value: Option<&Value>, min: f64, max: f64) -> i64 {
    let n = js_number(value);
    if n.is_nan() {
        return min as i64;
    }
    n.trunc().clamp(min, max) as i64
}

pub(crate) fn text<'a>(body: &'a Value, key: &str) -> &'a str {
    body.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
}

/// Longitud como `maxLength` del navegador (unidades UTF-16).
pub(crate) fn too_long(value: &str, max: usize) -> bool {
    value.encode_utf16().count() > max
}

fn invite(body: &Value) -> Result<&str, Failure> {
    let code = text(body, "invite_code");
    if too_long(code, MAX_INVITE) {
        return Err(Failure::Invalid("El código de invitación no es válido."));
    }
    Ok(code)
}

/// Igual que la ruta que crea `uploadClubPostImage`: solo la carpeta propia.
fn own_image(path: &str, user_id: &str, club_id: i64) -> bool {
    path.strip_prefix(&format!("{user_id}/clubs/{club_id}/posts/"))
        .is_some_and(|name| {
            (1..=160).contains(&name.len())
                && !name.starts_with('.')
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
}

pub(crate) async fn user_id(catalog: &CatalogClient, token: &str) -> Result<String, Failure> {
    current_profile(catalog, token)
        .await?
        .as_ref()
        .and_then(|profile| profile.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(Failure::Forbidden("Completa tu perfil para participar."))
}

/// `POST /api/me/clubs/join`: entrar en un club privado solo con el código.
pub async fn join_by_code(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let code = invite(&body)?.to_uppercase();
    if code.is_empty() {
        return Err(Failure::Invalid("Introduce el código de invitación.").into());
    }
    let id = rpc(
        &catalog,
        token,
        "join_reading_club_by_code",
        json!({"p_invite_code": code}),
    )
    .await?
    .as_i64()
    .ok_or(Failure::Upstream)?;
    Ok(private(json!({"ok": true, "club_id": id})))
}

/// `PUT /api/me/clubs/{club_id}/membership`.
pub async fn join(
    State(catalog): State<Option<CatalogClient>>,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let code = Some(invite(&body)?).filter(|code| !code.is_empty());
    rpc(
        &catalog,
        token,
        "join_reading_club",
        json!({"p_club_id": id, "p_invite_code": code}),
    )
    .await?;
    Ok(private(json!({"ok": true})))
}

/// `DELETE /api/me/clubs/{club_id}/membership`.
pub async fn leave(
    State(catalog): State<Option<CatalogClient>>,
    Path(club_id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    rpc(
        &catalog,
        token,
        "leave_reading_club",
        json!({"p_club_id": id}),
    )
    .await?;
    Ok(private(json!({"ok": true})))
}

/// `PUT /api/me/clubs/{club_id}/progress`.
pub async fn progress(
    State(catalog): State<Option<CatalogClient>>,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    rpc(
        &catalog,
        token,
        "update_reading_club_progress",
        json!({
            "p_club_id": id,
            "p_current_chapter": count(body.get("current_chapter"), 1.0, MAX_COUNT),
            "p_current_page": count(body.get("current_page"), 0.0, MAX_COUNT),
            "p_progress": count(body.get("progress"), 0.0, 100.0),
        }),
    )
    .await?;
    Ok(private(json!({"ok": true})))
}

/// `PUT /api/me/clubs/{club_id}/read`: marca el chat general como leído.
pub async fn mark_read(
    State(catalog): State<Option<CatalogClient>>,
    Path(club_id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    rpc(
        &catalog,
        token,
        "mark_reading_club_general_chat_read",
        json!({"p_club_id": id}),
    )
    .await?;
    Ok(private(json!({"ok": true})))
}

/// `POST /api/me/clubs/{club_id}/posts`. La imagen, si la hay, ya está subida
/// a Storage por el navegador; aquí solo llega su ruta.
pub async fn create_post(
    State(catalog): State<Option<CatalogClient>>,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let (content, quote, image) = (
        text(&body, "content"),
        text(&body, "quote_text"),
        text(&body, "image_path"),
    );
    if content.is_empty() && quote.is_empty() && image.is_empty() {
        return Err(Failure::Invalid("Escribe algo, añade una cita o escoge una imagen.").into());
    }
    if too_long(content, MAX_CONTENT) || too_long(quote, MAX_QUOTE) {
        return Err(Failure::Invalid("El mensaje es demasiado largo.").into());
    }
    let channel = if text(&body, "channel") == "chapter" {
        "chapter"
    } else {
        "general"
    };
    let chapter = (channel == "chapter").then(|| count(body.get("chapter_number"), 1.0, MAX_COUNT));
    let parent = match body.get("parent_post_id") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_i64().filter(|id| *id > 0).ok_or(Failure::Invalid(
            "No se ha podido identificar el mensaje al que respondes.",
        ))?),
    };
    let user = user_id(&catalog, token).await?;
    if !image.is_empty() && !own_image(image, &user, id) {
        return Err(Failure::Invalid("La imagen no es válida.").into());
    }
    if let Some(parent) = parent {
        let rows = send(
            &catalog,
            token,
            Method::GET,
            "/rest/v1/reading_club_posts",
            &[
                ("select", "id,club_id,channel,chapter_number".to_owned()),
                ("id", format!("eq.{parent}")),
            ],
            None,
        )
        .await?
        .map_err(|error| failure(&error))?;
        let same = rows.get(0).is_some_and(|row| {
            row.get("club_id").and_then(Value::as_i64) == Some(id)
                && row.get("channel").and_then(Value::as_str) == Some(channel)
                && (chapter.is_none()
                    || row.get("chapter_number").and_then(Value::as_i64) == chapter)
        });
        if !same {
            return Err(
                Failure::Invalid("Ese mensaje ya no pertenece a esta conversación.").into(),
            );
        }
    }
    let rows = send(
        &catalog,
        token,
        Method::POST,
        "/rest/v1/reading_club_posts",
        &[("select", "id".to_owned())],
        Some(&json!({
            "club_id": id,
            "user_id": user,
            "channel": channel,
            "chapter_number": chapter,
            "parent_post_id": parent,
            "content": content,
            "quote_text": quote,
            "image_path": image,
            "contains_spoilers": body.get("contains_spoilers") == Some(&Value::Bool(true)),
        })),
    )
    .await?
    .map_err(|error| match failure(&error) {
        Failure::Forbidden(_) => Failure::Forbidden("No puedes escribir en esta conversación."),
        other => other,
    })?;
    let post_id = rows
        .pointer("/0/id")
        .and_then(Value::as_i64)
        .ok_or(Failure::Upstream)?;
    Ok(private(json!({"ok": true, "id": post_id})))
}

/// `POST /api/me/club-posts/{post_id}/reaction`: pone o quita la reacción
/// propia y devuelve si queda activa.
pub async fn toggle_reaction(
    State(catalog): State<Option<CatalogClient>>,
    Path(post_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = post(&post_id)?;
    let reaction = if text(&body, "reaction") == "leaf" {
        "leaf"
    } else {
        "heart"
    };
    let user = user_id(&catalog, token).await?;
    let path = "/rest/v1/reading_club_post_reactions";
    let mine = [
        ("select", "post_id".to_owned()),
        ("post_id", format!("eq.{id}")),
        ("user_id", format!("eq.{user}")),
        ("reaction", format!("eq.{reaction}")),
    ];
    let removed = send(&catalog, token, Method::DELETE, path, &mine, None)
        .await?
        .map_err(|error| failure(&error))?;
    if removed.as_array().is_some_and(|rows| !rows.is_empty()) {
        return Ok(private(json!({"ok": true, "active": false})));
    }
    let row = json!({"post_id": id, "user_id": user, "reaction": reaction});
    let added = send(
        &catalog,
        token,
        Method::POST,
        path,
        &[("select", "post_id".to_owned())],
        Some(&row),
    )
    .await?;
    if let Err(error) = added {
        match error.get("code").and_then(Value::as_str) {
            // Dos pulsaciones a la vez: la reacción ya está puesta.
            Some("23505") => {}
            Some("23503") => return Err(Failure::NotFound("El mensaje no existe.").into()),
            _ => return Err(failure(&error).into()),
        }
    }
    Ok(private(json!({"ok": true, "active": true})))
}

/// `PUT /api/me/club-posts/{post_id}/moderation`. A diferencia de la web, una
/// acción desconocida se rechaza en vez de marcar el mensaje como spoiler.
pub async fn moderate(
    State(catalog): State<Option<CatalogClient>>,
    Path(post_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = post(&post_id)?;
    let action = text(&body, "action");
    if !["delete", "spoiler", "safe"].contains(&action) {
        return Err(Failure::Invalid("La acción de moderación no es válida.").into());
    }
    rpc(
        &catalog,
        token,
        "moderate_reading_club_post",
        json!({"p_post_id": id, "p_action": action}),
    )
    .await?;
    Ok(private(json!({"ok": true})))
}
