//! Gestión de un club: citas, miembros, ajustes, capítulos, plan y marcapáginas.
//!
//! Reproduce las escrituras de creadoras y moderadoras de
//! `frontend/src/lib/clubsApi.js`. Quién puede hacer cada cosa lo deciden las
//! funciones SQL y RLS con el token de la sesión; Rust valida la entrada.

use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
    response::Response,
};
use reqwest::Method;
use serde_json::{Value, json};

use crate::{
    ApiError, CatalogClient,
    club_writes::{club, count, failure, parse_id, rpc, send, text, too_long, user_id},
    session::{Failure, bearer_token, private, safe_uuid, unconfigured},
};

const MAX_CHAPTERS: usize = 160;
const MAX_RULES: usize = 12;
const MAX_PAGE: i64 = 100_000;
pub(crate) const MEETINGS: &str = "/rest/v1/reading_club_meetings";
const EVENT_TYPES: [&str; 5] = ["meeting", "reading", "debate", "deadline", "other"];

type Reply = Result<Response, ApiError>;
type Catalog = State<Option<CatalogClient>>;

fn done() -> Reply {
    Ok(private(json!({"ok": true})))
}

/// Texto recortado con un tope, para no reenviar cuerpos desmesurados.
pub(crate) fn limited<'a>(body: &'a Value, key: &str, max: usize) -> Result<&'a str, Failure> {
    let value = text(body, key);
    if too_long(value, max) {
        return Err(Failure::Invalid("Hay un texto demasiado largo."));
    }
    Ok(value)
}

/// Fecha ISO opcional. Aquí solo se filtra la forma: PostgreSQL la interpreta.
pub(crate) fn date<'a>(body: &'a Value, key: &str) -> Result<Option<&'a str>, Failure> {
    let value = text(body, key);
    if value.is_empty() {
        return Ok(None);
    }
    let valid = value.len() <= 40
        && value.as_bytes()[0].is_ascii_digit()
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || b"-:.+TZ".contains(&b));
    valid
        .then_some(Some(value))
        .ok_or(Failure::Invalid("La fecha no es válida."))
}

/// Ruta de Storage o dirección web; nunca otros esquemas como `javascript:`.
fn media<'a>(body: &'a Value, key: &str) -> Result<&'a str, Failure> {
    let value = limited(body, key, 2000)?;
    if value.contains(':') && !value.starts_with("https://") && !value.starts_with("http://") {
        return Err(Failure::Invalid("La imagen no es válida."));
    }
    Ok(value)
}

fn member(id: &str) -> Result<&str, Failure> {
    safe_uuid(id)
        .then_some(id)
        .ok_or(Failure::Invalid("La persona no es válida."))
}

fn meeting(id: &str) -> Result<i64, Failure> {
    parse_id(id, "El evento no es válido.")
}

fn meeting_values(body: &Value) -> Result<Value, Failure> {
    let title = match limited(body, "title", 200)? {
        "" => "Reunión del club",
        title => title,
    };
    let kind = Some(text(body, "event_type"))
        .filter(|kind| EVENT_TYPES.contains(kind))
        .unwrap_or("meeting");
    Ok(json!({
        "title": title,
        "starts_at": date(body, "starts_at")?.ok_or(Failure::Invalid("Elige la fecha del evento."))?,
        "ends_at": date(body, "ends_at")?,
        "location": limited(body, "location", 500)?,
        "description": limited(body, "description", 5000)?,
        "event_type": kind,
    }))
}

/// `POST /api/me/clubs/{club_id}/meetings`.
pub async fn create_meeting(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let mut row = meeting_values(&body)?;
    row["club_id"] = json!(id);
    row["created_by"] = json!(user_id(&catalog, token).await?);
    let select = [("select", "id".to_owned())];
    let rows = send(&catalog, token, Method::POST, MEETINGS, &select, Some(&row))
        .await?
        .map_err(|error| failure(&error))?;
    let id = rows
        .pointer("/0/id")
        .and_then(Value::as_i64)
        .ok_or(Failure::Upstream)?;
    Ok(private(json!({"ok": true, "id": id})))
}

/// Edita o borra una cita. RLS deja sin filas a quien no puede gestionarla: en
/// ese caso es un error, no un falso «guardado».
async fn change_meeting(
    catalog: Option<CatalogClient>,
    headers: &HeaderMap,
    id: &str,
    body: Option<&Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(headers).ok_or(Failure::Unauthorized)?;
    let filter = [
        ("select", "id".to_owned()),
        ("id", format!("eq.{}", meeting(id)?)),
    ];
    let values = body.map(meeting_values).transpose()?;
    let method = if values.is_some() {
        Method::PATCH
    } else {
        Method::DELETE
    };
    let rows = send(&catalog, token, method, MEETINGS, &filter, values.as_ref())
        .await?
        .map_err(|error| failure(&error))?;
    if rows.as_array().is_none_or(Vec::is_empty) {
        return Err(
            Failure::NotFound("El evento no existe o no tienes permiso para cambiarlo.").into(),
        );
    }
    done()
}

/// `PUT /api/me/club-meetings/{meeting_id}`.
pub async fn update_meeting(
    State(catalog): Catalog,
    Path(meeting_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    change_meeting(catalog, &headers, &meeting_id, Some(&body)).await
}

/// `DELETE /api/me/club-meetings/{meeting_id}`.
pub async fn delete_meeting(
    State(catalog): Catalog,
    Path(meeting_id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    change_meeting(catalog, &headers, &meeting_id, None).await
}

/// `PUT /api/me/clubs/{club_id}/members/{user_id}`: cambia el rol.
pub async fn set_role(
    State(catalog): Catalog,
    Path((club_id, user)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let role = text(&body, "role");
    if !["moderator", "member"].contains(&role) {
        return Err(Failure::Invalid("El rol no es válido.").into());
    }
    let args = json!({"p_club_id": club(&club_id)?, "p_user_id": member(&user)?, "p_role": role});
    rpc(&catalog, token, "set_reading_club_member_role", args).await?;
    done()
}

/// `DELETE /api/me/clubs/{club_id}/members/{user_id}`.
pub async fn remove_member(
    State(catalog): Catalog,
    Path((club_id, user)): Path<(String, String)>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let args = json!({"p_club_id": club(&club_id)?, "p_user_id": member(&user)?});
    rpc(&catalog, token, "remove_reading_club_member", args).await?;
    done()
}

/// `DELETE /api/me/clubs/{club_id}`.
pub async fn delete_club(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let args = json!({"p_club_id": club(&club_id)?});
    rpc(&catalog, token, "delete_reading_club", args).await?;
    done()
}

/// `PUT /api/me/clubs/{club_id}/settings`. La visibilidad debe ser explícita:
/// un valor desconocido no puede convertir en público un club privado.
pub async fn save_settings(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let visibility = text(&body, "visibility");
    if !["public", "private"].contains(&visibility) {
        return Err(Failure::Invalid("La visibilidad no es válida.").into());
    }
    let rules: Vec<&str> = body
        .get("rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|rule| !rule.is_empty())
        .take(MAX_RULES)
        .collect();
    let args = json!({
        "p_club_id": id,
        "p_name": limited(&body, "name", 200)?,
        "p_description": limited(&body, "description", 5000)?,
        "p_visibility": visibility,
        "p_banner_url": media(&body, "banner_url")?,
        "p_icon_url": media(&body, "icon_url")?,
        "p_rules": rules,
    });
    rpc(&catalog, token, "update_reading_club_settings", args).await?;
    done()
}

/// `PUT /api/me/clubs/{club_id}/chapters`: sustituye el mapa de capítulos.
pub async fn save_chapters(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let rows = body.get("chapters").and_then(Value::as_array);
    let rows = rows
        .filter(|rows| !rows.is_empty())
        .ok_or(Failure::Invalid("Añade al menos un capítulo."))?;
    // La función SQL borra el mapa anterior: mejor rechazar que recortar.
    if rows.len() > MAX_CHAPTERS {
        return Err(Failure::Invalid("Un club admite hasta 160 capítulos.").into());
    }
    let mut previous = 0;
    let mut chapters = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let end_page = match row.get("end_page") {
            None | Some(Value::Null) => None,
            Some(page) => Some(
                page.as_i64()
                    .filter(|page| (1..=MAX_PAGE).contains(page))
                    .ok_or(Failure::Invalid(
                        "La página final de un capítulo no es válida.",
                    ))?,
            ),
        };
        if let Some(page) = end_page {
            if page <= previous {
                return Err(Failure::Invalid(
                    "Las páginas finales deben crecer de un capítulo al siguiente.",
                )
                .into());
            }
            previous = page;
        }
        let title = match limited(row, "title", 500)? {
            "" => format!("Capítulo {}", index + 1),
            title => title.to_owned(),
        };
        chapters.push(json!({"title": title, "end_page": end_page}));
    }
    let args = json!({"p_club_id": id, "p_chapters": chapters});
    rpc(&catalog, token, "replace_reading_club_chapters", args).await?;
    done()
}

/// `PUT /api/me/clubs/{club_id}/plan`.
pub async fn save_plan(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    // `Number.parseInt(value, 10) || 7`: sin días válidos, una semana.
    let days = match count(body.get("interval_days"), 0.0, 365.0) {
        0 => 7,
        days => days,
    };
    let args = json!({
        "p_club_id": club(&club_id)?,
        "p_enabled": body.get("enabled") == Some(&Value::Bool(true)),
        "p_unlocked_chapter": count(body.get("unlocked_chapter"), 1.0, 160.0),
        "p_next_unlock_at": date(&body, "next_unlock_at")?,
        "p_interval_days": days,
        "p_chapters_per_period": count(body.get("chapters_per_period"), 1.0, 50.0),
    });
    rpc(&catalog, token, "update_reading_club_plan", args).await?;
    done()
}

/// `POST /api/me/clubs/{club_id}/bookmarks`: concede un marcapáginas.
pub async fn award_bookmark(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let label = limited(&body, "label", 200)?;
    if label.is_empty() {
        return Err(Failure::Invalid("Escribe un nombre para el marcapáginas.").into());
    }
    let args = json!({
        "p_club_id": id,
        "p_user_id": member(text(&body, "user_id"))?,
        "p_label": label,
        "p_description": limited(&body, "description", 1000)?,
    });
    let id = rpc(&catalog, token, "award_reading_club_bookmark", args)
        .await?
        .as_i64()
        .ok_or(Failure::Upstream)?;
    Ok(private(json!({"ok": true, "id": id})))
}

/// `DELETE /api/me/club-bookmarks/{bookmark_id}`.
pub async fn revoke_bookmark(
    State(catalog): Catalog,
    Path(bookmark_id): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = parse_id(&bookmark_id, "El marcapáginas no es válido.")?;
    let args = json!({"p_achievement_id": id});
    rpc(&catalog, token, "revoke_reading_club_bookmark", args).await?;
    done()
}
