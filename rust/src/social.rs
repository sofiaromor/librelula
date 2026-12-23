//! Amigos, conexiones y notificaciones.
//!
//! Reproduce `friendsApi.js` y las llamadas con sesión de `notificationsApi.js`
//! (el aviso en tiempo real se queda en el navegador). Todo va con el token de
//! la persona y la identidad sale siempre de su perfil, nunca de la petición.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
    routing::{get, put},
};
use reqwest::{Method, RequestBuilder};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::{
    ApiError, CatalogClient, api_error,
    clubs_hub::in_list,
    library_writes::now_utc_iso,
    session::{
        Failure, bearer_token, current_profile, delete_rows, get_json, private, safe_uuid,
        send_json, unconfigured,
    },
};

const PROFILE_SELECT: &str = "id,username,display_name,friend_code,avatar,bio";
const NOTIFICATION_SELECT: &str = "id,recipient_id,actor_id,type,actor_name,actor_avatar,activity_key,comment_preview,payload,read_at,created_at";
const NOTIFICATION_LIMIT: usize = 40;
/// Holgura de sobra para un Código Librélula; uno más largo no puede existir.
const MAX_CODE: usize = 64;

const PROFILE_ERROR: &str = "No se pudo cargar tu perfil social.";
const SEARCH_ERROR: &str = "No se pudo buscar ese código.";
const FOLLOW_ERROR: &str = "No se pudo añadir a esta persona.";
const UNFOLLOW_ERROR: &str = "No se pudo dejar de seguir.";
const FOLLOWING_ERROR: &str = "No se pudieron cargar tus amigos.";
const PROFILES_ERROR: &str = "No se pudieron cargar los perfiles.";
const CONNECTIONS_ERROR: &str = "No se pudieron cargar las conexiones.";
const LIST_ERROR: &str = "No se pudieron cargar las notificaciones.";
const COUNT_ERROR: &str = "No se pudo contar lo que tienes pendiente.";
const MARK_ERROR: &str = "No se pudieron marcar las notificaciones.";

type Catalog = State<Option<CatalogClient>>;
type Reply = Result<Response, ApiError>;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
        .route("/api/me/social/profile", get(my_profile))
        .route("/api/me/social/search", get(search))
        .route("/api/me/social/following", get(following))
        .route(
            "/api/me/social/following/{profile_id}",
            put(follow).delete(unfollow),
        )
        .route("/api/me/social/connections/{profile_id}", get(connections))
        .route("/api/me/social/notifications", get(notifications))
        .route("/api/me/social/notifications/read", put(mark_read))
}

/// La sesión caducada pide entrar; el resto, el mensaje propio de la función.
fn failed(message: &'static str) -> impl Fn(Failure) -> ApiError {
    move |failure| match failure {
        Failure::Unauthorized => failure.into(),
        _ => api_error(StatusCode::BAD_GATEWAY, message),
    }
}

fn session<'a>(
    catalog: &'a Option<CatalogClient>,
    headers: &'a HeaderMap,
) -> Result<(&'a CatalogClient, &'a str), ApiError> {
    let catalog = catalog.as_ref().ok_or_else(unconfigured)?;
    let token = bearer_token(headers).ok_or(Failure::Unauthorized)?;
    Ok((catalog, token))
}

/// Id del perfil de la sesión; `None` si todavía no tiene perfil.
async fn my_id(
    catalog: &CatalogClient,
    token: &str,
    message: &'static str,
) -> Result<Option<String>, ApiError> {
    let profile = current_profile(catalog, token)
        .await
        .map_err(failed(message))?;
    Ok(profile.and_then(|p| p.get("id")?.as_str().map(str::to_owned)))
}

async fn required_id(
    catalog: &CatalogClient,
    token: &str,
    message: &'static str,
) -> Result<String, ApiError> {
    my_id(catalog, token, message)
        .await?
        .ok_or_else(|| api_error(StatusCode::BAD_GATEWAY, message))
}

fn valid_id<'a>(id: &'a str, message: &'static str) -> Result<&'a str, Failure> {
    safe_uuid(id).then_some(id).ok_or(Failure::Invalid(message))
}

async fn rows(
    catalog: &CatalogClient,
    token: &str,
    table: &str,
    query: &[(&str, String)],
    message: &'static str,
) -> Result<Vec<Value>, ApiError> {
    get_json(catalog, token, &format!("/rest/v1/{table}"), query)
        .await
        .map_err(failed(message))
}

async fn my_profile(State(catalog): Catalog, headers: HeaderMap) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let me = required_id(catalog, token, PROFILE_ERROR).await?;
    let query = [
        ("select", PROFILE_SELECT.to_owned()),
        ("id", format!("eq.{me}")),
    ];
    let mut found = rows(catalog, token, "profiles", &query, PROFILE_ERROR).await?;
    // Como `.single()`: exactamente una fila.
    match (found.pop(), found.is_empty()) {
        (Some(profile), true) => Ok(private(json!({"ok": true, "profile": profile}))),
        _ => Err(api_error(StatusCode::BAD_GATEWAY, PROFILE_ERROR)),
    }
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    code: String,
}

/// Igual que `cleanFriendCode`: mayúsculas y solo letras, cifras y guiones.
fn clean_code(value: &str) -> String {
    value
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '-')
        .collect()
}

async fn search(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(params): Query<SearchQuery>,
) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let code = clean_code(&params.code);
    if code.is_empty() {
        return Err(Failure::Invalid("Introduce un Código Librélula.").into());
    }
    let not_found = || Ok(private(json!({"ok": true, "profile": null})));
    if code.len() > MAX_CODE {
        return not_found();
    }
    let me = required_id(catalog, token, SEARCH_ERROR).await?;
    let query = [
        ("select", PROFILE_SELECT.to_owned()),
        ("friend_code", format!("eq.{code}")),
    ];
    let mut found = rows(catalog, token, "profiles", &query, SEARCH_ERROR).await?;
    if found.len() > 1 {
        return Err(api_error(StatusCode::BAD_GATEWAY, SEARCH_ERROR));
    }
    let Some(mut profile) = found.pop() else {
        return not_found();
    };
    let Some(id) = profile
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| safe_uuid(id))
        .map(str::to_owned)
    else {
        return Err(api_error(StatusCode::BAD_GATEWAY, SEARCH_ERROR));
    };
    let query = [
        ("select", "following_id".to_owned()),
        ("follower_id", format!("eq.{me}")),
        ("following_id", format!("eq.{id}")),
    ];
    // Como en la web, si falla esta consulta se muestra como no seguida.
    let follows = rows(catalog, token, "user_follows", &query, SEARCH_ERROR)
        .await
        .unwrap_or_default();
    if let Some(object) = profile.as_object_mut() {
        object.insert("is_self".into(), json!(id == me));
        object.insert("is_following".into(), json!(follows.len() == 1));
    }
    Ok(private(json!({"ok": true, "profile": profile})))
}

async fn following(State(catalog): Catalog, headers: HeaderMap) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let me = required_id(catalog, token, FOLLOWING_ERROR).await?;
    let query = [
        ("select", "following_id,created_at".to_owned()),
        ("follower_id", format!("eq.{me}")),
        ("order", "created_at.desc".to_owned()),
    ];
    let follows = rows(catalog, token, "user_follows", &query, FOLLOWING_ERROR).await?;
    let ids: Vec<String> = follows
        .iter()
        .filter_map(|f| f.get("following_id")?.as_str().map(str::to_owned))
        .collect();
    if ids.is_empty() {
        return Ok(private(json!({"ok": true, "items": []})));
    }
    let query = [("select", PROFILE_SELECT.to_owned()), ("id", in_list(&ids))];
    let profiles = rows(catalog, token, "profiles", &query, PROFILES_ERROR).await?;
    let by_id: HashMap<&str, &Value> = profiles
        .iter()
        .filter_map(|p| Some((p.get("id")?.as_str()?, p)))
        .collect();
    let items: Vec<Value> = follows
        .iter()
        .filter_map(|follow| {
            let mut profile = (*by_id.get(follow.get("following_id")?.as_str()?)?).clone();
            profile
                .as_object_mut()?
                .insert("followed_at".into(), follow["created_at"].clone());
            Some(profile)
        })
        .collect();
    Ok(private(json!({"ok": true, "items": items})))
}

/// Envía una petición cuya respuesta no interesa o hay que examinar a mano
/// (cabeceras o código de error de PostgREST).
fn request(catalog: &CatalogClient, token: &str, method: Method, table: &str) -> RequestBuilder {
    catalog
        .client
        .request(method, format!("{}/rest/v1/{table}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .bearer_auth(token)
}

async fn follow(State(catalog): Catalog, headers: HeaderMap, Path(id): Path<String>) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let id = valid_id(&id, FOLLOW_ERROR)?.to_ascii_lowercase();
    let me = required_id(catalog, token, FOLLOW_ERROR).await?;
    if id.eq_ignore_ascii_case(&me) {
        return Err(Failure::Invalid("No puedes seguirte a ti misma.").into());
    }
    let response = request(catalog, token, Method::POST, "user_follows")
        .query(&[("on_conflict", "follower_id,following_id")])
        .header("prefer", "resolution=merge-duplicates,return=minimal")
        .json(&json!({"follower_id": me, "following_id": id}))
        .send()
        .await
        .map_err(|_| api_error(StatusCode::BAD_GATEWAY, FOLLOW_ERROR))?;
    match response.status() {
        status if status.is_success() => Ok(private(json!({"ok": true}))),
        StatusCode::UNAUTHORIZED => Err(Failure::Unauthorized.into()),
        _ => Err(api_error(StatusCode::BAD_GATEWAY, FOLLOW_ERROR)),
    }
}

async fn unfollow(State(catalog): Catalog, headers: HeaderMap, Path(id): Path<String>) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let id = valid_id(&id, UNFOLLOW_ERROR)?;
    let me = required_id(catalog, token, UNFOLLOW_ERROR).await?;
    let query = [
        ("follower_id", format!("eq.{me}")),
        ("following_id", format!("eq.{id}")),
    ];
    delete_rows(catalog, token, "/rest/v1/user_follows", &query)
        .await
        .map_err(failed(UNFOLLOW_ERROR))?;
    Ok(private(json!({"ok": true})))
}

#[derive(Deserialize)]
struct ConnectionsQuery {
    #[serde(default)]
    direction: String,
}

async fn connections(
    State(catalog): Catalog,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(params): Query<ConnectionsQuery>,
) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let id = valid_id(&id, CONNECTIONS_ERROR)?;
    let direction = if params.direction == "following" {
        "following"
    } else {
        "followers"
    };
    // La función SQL exige sesión (`auth.uid()`) y devuelve como mucho 100 filas.
    let data: Value = send_json(
        catalog,
        token,
        Method::POST,
        "/rest/v1/rpc/profile_social_connections",
        &[],
        Some((
            &json!({"p_profile_id": id, "p_direction": direction}),
            "return=representation",
        )),
    )
    .await
    .map_err(failed(CONNECTIONS_ERROR))?;
    let items = if data.is_array() { data } else { json!([]) };
    Ok(private(json!({"ok": true, "items": items})))
}

enum Notice {
    /// La migración de notificaciones aún no está aplicada.
    Missing,
    Failed(ApiError),
}

/// Misma regla que `isMissingNotificationsError`.
fn missing_notifications(code: &str, message: &str) -> bool {
    let message = message.trim().to_lowercase();
    ["42p01", "pgrst205", "pgrst204"].contains(&code)
        || (message.contains("notification")
            && [
                "does not exist",
                "not found",
                "could not find",
                "schema cache",
                "relation",
            ]
            .iter()
            .any(|part| message.contains(part)))
}

async fn checked(
    request: RequestBuilder,
    message: &'static str,
) -> Result<reqwest::Response, Notice> {
    let failed = || Notice::Failed(api_error(StatusCode::BAD_GATEWAY, message));
    let response = request.send().await.map_err(|_| failed())?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status == StatusCode::UNAUTHORIZED {
        return Err(Notice::Failed(Failure::Unauthorized.into()));
    }
    let error: Value = response.json().await.unwrap_or_default();
    let text = |key: &str| error.get(key).and_then(Value::as_str).unwrap_or_default();
    Err(if missing_notifications(text("code"), text("message")) {
        Notice::Missing
    } else {
        failed()
    })
}

fn unavailable() -> Response {
    private(json!({"ok": true, "available": false, "notifications": [], "unreadCount": 0}))
}

#[derive(Deserialize)]
struct NotificationsQuery {
    #[serde(default)]
    limit: String,
}

fn safe_limit(value: &str) -> usize {
    match value.parse::<i64>() {
        Ok(0) | Err(_) => NOTIFICATION_LIMIT,
        Ok(n) => n.clamp(1, NOTIFICATION_LIMIT as i64) as usize,
    }
}

async fn notifications(
    State(catalog): Catalog,
    headers: HeaderMap,
    Query(params): Query<NotificationsQuery>,
) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let Some(me) = my_id(catalog, token, LIST_ERROR).await? else {
        return Ok(private(
            json!({"ok": true, "available": true, "notifications": [], "unreadCount": 0}),
        ));
    };
    let mine = format!("eq.{me}");
    let list = async {
        let query = [
            ("select", NOTIFICATION_SELECT.to_owned()),
            ("recipient_id", mine.clone()),
            ("order", "created_at.desc".to_owned()),
            ("limit", safe_limit(&params.limit).to_string()),
        ];
        let response = checked(
            request(catalog, token, Method::GET, "notifications").query(&query),
            LIST_ERROR,
        )
        .await?;
        response
            .json::<Vec<Value>>()
            .await
            .map_err(|_| Notice::Failed(api_error(StatusCode::BAD_GATEWAY, LIST_ERROR)))
    };
    let count = async {
        let query = [
            ("select", "id"),
            ("recipient_id", mine.as_str()),
            ("read_at", "is.null"),
        ];
        let response = checked(
            request(catalog, token, Method::HEAD, "notifications")
                .header("prefer", "count=exact")
                .query(&query),
            COUNT_ERROR,
        )
        .await?;
        // `Content-Range: 0-24/25` o `*/0`.
        Ok(response
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()?.rsplit('/').next()?.parse::<u64>().ok())
            .unwrap_or(0))
    };
    match tokio::join!(list, count) {
        (Err(Notice::Missing), _) | (_, Err(Notice::Missing)) => Ok(unavailable()),
        (Err(Notice::Failed(error)), _) | (_, Err(Notice::Failed(error))) => Err(error),
        (Ok(mut list), Ok(unread)) => {
            // Defensa en profundidad: nunca avisos de otra persona.
            list.retain(|row| row.get("recipient_id").and_then(Value::as_str) == Some(&me));
            Ok(private(json!({
                "ok": true, "available": true, "notifications": list, "unreadCount": unread,
            })))
        }
    }
}

/// Lista de ids sin repetir. Vacía significa «todas las mías», así que algo
/// inválido se rechaza en lugar de descartarse.
fn read_ids(body: &Value) -> Result<Vec<String>, Failure> {
    let invalid = || Failure::Invalid(MARK_ERROR);
    let values = body
        .get("ids")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let mut ids: Vec<String> = Vec::new();
    for value in values {
        let id = value
            .as_str()
            .filter(|id| safe_uuid(id))
            .ok_or_else(invalid)?;
        if ids.len() < NOTIFICATION_LIMIT && !ids.iter().any(|known| known == id) {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

async fn mark_read(State(catalog): Catalog, headers: HeaderMap, Json(body): Json<Value>) -> Reply {
    let (catalog, token) = session(&catalog, &headers)?;
    let ids = read_ids(&body)?;
    let count = ids.len();
    let done = |available: bool, count: usize| {
        Ok(private(
            json!({"ok": true, "available": available, "count": count}),
        ))
    };
    let Some(me) = my_id(catalog, token, MARK_ERROR).await? else {
        return done(true, count);
    };
    let mut query = vec![
        ("recipient_id", format!("eq.{me}")),
        ("read_at", "is.null".to_owned()),
    ];
    if !ids.is_empty() {
        query.push(("id", in_list(&ids)));
    }
    let update = request(catalog, token, Method::PATCH, "notifications")
        .query(&query)
        .header("prefer", "return=minimal")
        .json(&json!({"read_at": now_utc_iso()}));
    match checked(update, MARK_ERROR).await {
        Ok(_) => done(true, count),
        Err(Notice::Missing) => done(false, 0),
        Err(Notice::Failed(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_codes_and_limits_are_cleaned_like_the_web() {
        assert_eq!(clean_code("  lib- ab 12&or=(x) "), "LIB-AB12ORX");
        assert_eq!(clean_code("¡!"), "");
        assert_eq!(safe_limit(""), 40);
        assert_eq!(safe_limit("0"), 40);
        assert_eq!(safe_limit("-3"), 1);
        assert_eq!(safe_limit("500"), 40);
        assert_eq!(safe_limit("7"), 7);
    }

    #[test]
    fn a_missing_table_is_told_apart_from_other_errors() {
        assert!(missing_notifications(
            "PGRST205",
            "Could not find the table 'public.notifications' in the schema cache"
        ));
        assert!(!missing_notifications(
            "42501",
            "permission denied for table notifications"
        ));
    }
}
