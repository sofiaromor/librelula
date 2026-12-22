//! Lecturas de la persona que ha iniciado sesión (paso 4 del plan).
//!
//! La API no tiene permisos propios: reenvía a Supabase el token de acceso de
//! la sesión que trae cada petición (`Authorization: Bearer ...`) junto con la
//! clave publicable, de modo que RLS decide qué filas ve cada persona. Nunca se
//! usa una clave `service_role`, nunca se guarda ni registra el token y no hay
//! cachés compartidas entre peticiones.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiError, CatalogClient, api_error};

const MAX_TOKEN_LEN: usize = 8192;
const MAX_BYTES: usize = 4_000_000;
const PROFILE_FIELDS: &str = "id,legacy_id,username,avatar,bio,is_admin";
/// Mismas columnas que `getMyLibrary` en `frontend/src/lib/library.js`.
const LIBRARY_FIELDS: &str = "id,legacy_user_id,book_id,status,progress,score,notes,started_at,finished_at,added_at,books(id,title,author,cover,synopsis,pages,isbn,hero_color,genre,year)";
const STATUSES: [&str; 6] = [
    "reading",
    "rereading",
    "paused",
    "completed",
    "planned",
    "dropped",
];

pub(crate) enum Failure {
    Unauthorized,
    Upstream,
    /// 400 con un mensaje para la persona usuaria.
    Invalid(&'static str),
    /// 404 con un mensaje para la persona usuaria.
    NotFound(&'static str),
    /// 403 con un mensaje para la persona usuaria.
    Forbidden(&'static str),
}

impl From<Failure> for ApiError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Unauthorized => api_error(
                StatusCode::UNAUTHORIZED,
                "Inicia sesión para usar tu biblioteca.",
            ),
            Failure::Upstream => api_error(
                StatusCode::BAD_GATEWAY,
                "No se pudo completar la operación con tu biblioteca.",
            ),
            Failure::Invalid(message) => api_error(StatusCode::BAD_REQUEST, message),
            Failure::NotFound(message) => api_error(StatusCode::NOT_FOUND, message),
            Failure::Forbidden(message) => api_error(StatusCode::FORBIDDEN, message),
        }
    }
}

/// Devuelve el token solo si tiene forma de JWT; si no, la petición se rechaza
/// sin llegar a Supabase.
pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ")?;
    let valid = token.len() <= MAX_TOKEN_LEN
        && token.split('.').count() == 3
        && token.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        });
    valid.then_some(token)
}

pub(crate) fn safe_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            matches!(i, 8 | 13 | 18 | 23) == (b == b'-') && (b == b'-' || b.is_ascii_hexdigit())
        })
}

/// `GET` como visitante (sin token) o en nombre de la sesión (con token).
pub(crate) async fn get_json_as<T: for<'de> Deserialize<'de>>(
    catalog: &CatalogClient,
    token: Option<&str>,
    path: &str,
    query: &[(&str, String)],
) -> Result<T, Failure> {
    match token {
        Some(token) => get_json(catalog, token, path, query).await,
        None => {
            let request = catalog
                .client
                .get(format!("{}{path}", catalog.rest_base))
                .header("apikey", &catalog.publishable_key)
                .query(query);
            read_response(request).await
        }
    }
}

pub(crate) async fn get_json<T: for<'de> Deserialize<'de>>(
    catalog: &CatalogClient,
    token: &str,
    path: &str,
    query: &[(&str, String)],
) -> Result<T, Failure> {
    send_json(catalog, token, reqwest::Method::GET, path, query, None).await
}

/// Petición a Supabase en nombre de la sesión; `body` va como JSON con su
/// cabecera `Prefer` (p. ej. `return=representation`).
pub(crate) async fn send_json<T: for<'de> Deserialize<'de>>(
    catalog: &CatalogClient,
    token: &str,
    method: reqwest::Method,
    path: &str,
    query: &[(&str, String)],
    body: Option<(&Value, &str)>,
) -> Result<T, Failure> {
    let mut request = catalog
        .client
        .request(method, format!("{}{path}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .bearer_auth(token)
        .query(query);
    if let Some((body, prefer)) = body {
        request = request.header("prefer", prefer).json(body);
    }
    read_response(request).await
}

/// `DELETE` en nombre de la sesión; devuelve las filas borradas.
pub(crate) async fn delete_rows(
    catalog: &CatalogClient,
    token: &str,
    path: &str,
    query: &[(&str, String)],
) -> Result<Vec<Value>, Failure> {
    let request = catalog
        .client
        .delete(format!("{}{path}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .header("prefer", "return=representation")
        .bearer_auth(token)
        .query(query);
    read_response(request).await
}

async fn read_response<T: for<'de> Deserialize<'de>>(
    request: reqwest::RequestBuilder,
) -> Result<T, Failure> {
    let response = request.send().await.map_err(|_| Failure::Upstream)?;
    match response.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Failure::Unauthorized),
        status if !status.is_success() => return Err(Failure::Upstream),
        _ => {}
    }
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Failure::Upstream)? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(Failure::Upstream);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| Failure::Upstream)
}

#[derive(Deserialize)]
struct AuthUser {
    id: String,
}

/// Perfil de la sesión, como `getCurrentProfile`; `None` si aún no tiene perfil.
pub(crate) async fn current_profile(
    catalog: &CatalogClient,
    token: &str,
) -> Result<Option<Value>, Failure> {
    let user: AuthUser = get_json(catalog, token, "/auth/v1/user", &[]).await?;
    if !safe_uuid(&user.id) {
        return Err(Failure::Unauthorized);
    }
    let rows: Vec<Value> = get_json(
        catalog,
        token,
        "/rest/v1/profiles",
        &[
            ("select", PROFILE_FIELDS.to_owned()),
            ("id", format!("eq.{}", user.id)),
        ],
    )
    .await?;
    // Defensa en profundidad: solo se acepta el perfil de esta misma sesión.
    Ok(rows
        .into_iter()
        .find(|row| row.get("id").and_then(Value::as_str) == Some(user.id.as_str())))
}

fn build_counts(items: &[Value]) -> Value {
    let mut counts = serde_json::Map::new();
    counts.insert("all".into(), json!(items.len()));
    for status in STATUSES {
        let n = items
            .iter()
            .filter(|item| {
                item.get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("planned")
                    == status
            })
            .count();
        counts.insert(status.into(), json!(n));
    }
    Value::Object(counts)
}

pub(crate) fn private(body: Value) -> Response {
    let mut response = Json(body).into_response();
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Authorization"));
    response
}

pub(crate) fn unconfigured() -> ApiError {
    api_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "Configura la conexión con Supabase.",
    )
}

pub async fn me(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let profile = current_profile(&catalog, token).await?;
    Ok(private(json!({"ok": true, "profile": profile})))
}

pub async fn my_library(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let profile = current_profile(&catalog, token).await?;
    let Some(legacy_id) = profile
        .as_ref()
        .and_then(|p| p.get("legacy_id"))
        .and_then(Value::as_i64)
    else {
        return Ok(private(
            json!({"ok": true, "profile": profile, "items": [], "counts": build_counts(&[])}),
        ));
    };
    let rows: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/user_books",
        &[
            ("select", LIBRARY_FIELDS.to_owned()),
            ("legacy_user_id", format!("eq.{legacy_id}")),
            ("order", "id.desc".to_owned()),
        ],
    )
    .await?;
    // Defensa en profundidad: aunque RLS fallara, nunca se mezclan filas ajenas.
    let items: Vec<Value> = rows
        .into_iter()
        .filter(|row| row.get("legacy_user_id").and_then(Value::as_i64) == Some(legacy_id))
        .map(|mut row| {
            if let Some(object) = row.as_object_mut() {
                let book = object.remove("books").unwrap_or(Value::Null);
                object.insert("book".into(), book);
            }
            row
        })
        .collect();
    let counts = build_counts(&items);
    Ok(private(
        json!({"ok": true, "profile": profile, "items": items, "counts": counts}),
    ))
}
