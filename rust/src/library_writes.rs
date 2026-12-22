//! Escrituras de la biblioteca personal: estado, progreso y puntuación.
//!
//! Reproduce `saveCatalogUserBookStatus`, `saveCatalogUserBookProgress`
//! (`frontend/src/lib/catalogApi.js`) y `updateLibraryScore`
//! (`frontend/src/lib/library.js`). Todas las llamadas usan el token de la
//! sesión, así que RLS sigue decidiendo qué filas puede tocar cada persona.

use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
    response::Response,
};
use serde_json::{Map, Value, json};

use crate::{
    ApiError, CatalogClient,
    session::{Failure, bearer_token, current_profile, get_json, private, send_json, unconfigured},
};

pub const VALID_STATUSES: [&str; 6] = [
    "planned",
    "reading",
    "paused",
    "completed",
    "dropped",
    "rereading",
];
const EXISTING_FIELDS: &str =
    "id,status,progress,started_at,finished_at,read_count,paused_at,dropped_at";
const SAVED_FIELDS: &str = "book_id,status,progress,score,notes,started_at,finished_at,read_count,paused_at,dropped_at,progress_mode,total_minutes,minutes_read,total_chapters,current_chapter";
const RETURN: &str = "return=representation";

/// Fecha UTC de hoy en formato `AAAA-MM-DD`, como `new Date().toISOString().slice(0, 10)`.
pub fn today_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    civil_date((secs / 86_400) as i64)
}

/// Instante UTC actual en ISO 8601, como `new Date().toISOString()` (sin milisegundos).
pub fn now_utc_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let rest = secs % 86_400;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        civil_date((secs / 86_400) as i64),
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Días desde 1970-01-01 a fecha civil (algoritmo de Howard Hinnant).
pub fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `Number(value)` de JavaScript para los valores que llegan en JSON.
pub(crate) fn js_number(value: Option<&Value>) -> f64 {
    match value {
        None | Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) if s.trim().is_empty() => 0.0,
        Some(Value::String(s)) => s.trim().parse().unwrap_or(f64::NAN),
        Some(_) => f64::NAN,
    }
}

/// `Math.round(Number(value) || 0)`, sin negativos.
fn whole(value: Option<&Value>) -> i64 {
    let n = js_number(value);
    if n.is_finite() {
        n.round().max(0.0) as i64
    } else {
        0
    }
}

fn text(row: Option<&Value>, key: &str) -> Option<String> {
    row.and_then(|r| r.get(key))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Mismas transiciones que `buildStatusPatch` de la web.
pub fn build_status_patch(existing: Option<&Value>, status: &str, today: &str) -> Value {
    let previous = text(existing, "status").unwrap_or_default();
    let mut progress = js_number(existing.and_then(|r| r.get("progress"))).clamp(0.0, 100.0);
    if progress.is_nan() {
        progress = 0.0;
    }
    let mut started = text(existing, "started_at");
    let mut finished = text(existing, "finished_at");
    let mut paused = text(existing, "paused_at");
    let mut dropped = text(existing, "dropped_at");
    let mut read_count = whole(existing.and_then(|r| r.get("read_count")));
    let today = Some(today.to_owned());

    match status {
        "planned" => {
            progress = 0.0;
            (started, finished, paused, dropped) = (None, None, None, None);
        }
        "reading" => {
            if progress >= 100.0 || ["completed", "rereading"].contains(&previous.as_str()) {
                progress = 0.0;
            }
            started = started.or(today);
            (finished, paused, dropped) = (None, None, None);
        }
        "paused" => {
            started = started.or(today.clone());
            (finished, paused, dropped) = (None, today, None);
        }
        "rereading" => {
            progress = 0.0;
            (started, finished, paused, dropped) = (today, None, None, None);
            if previous != "rereading" {
                read_count = read_count.max(1) + 1;
            }
        }
        "completed" => {
            progress = 100.0;
            started = started.or(today.clone());
            (finished, paused, dropped) = (today, None, None);
            if previous != "completed" {
                read_count = read_count.max(1);
            }
        }
        "dropped" => {
            (finished, paused, dropped) = (None, None, today);
        }
        _ => {}
    }
    json!({
        "status": status,
        "progress": progress as i64,
        "started_at": started,
        "finished_at": finished,
        "read_count": read_count,
        "paused_at": paused,
        "dropped_at": dropped,
    })
}

/// Mismos cálculos que `saveCatalogUserBookProgress`; devuelve el parche y,
/// en modo capítulos, el total que se guarda como metadato del libro.
pub fn build_progress_patch(
    existing: Option<&Value>,
    input: &Value,
    today: &str,
) -> (Value, Option<i64>) {
    let mode = input
        .get("progress_mode")
        .and_then(Value::as_str)
        .filter(|m| ["percentage", "minutes", "chapters"].contains(m))
        .unwrap_or("percentage");
    let total_minutes = whole(input.get("total_minutes"));
    let minutes_read = whole(input.get("minutes_read")).min(if total_minutes > 0 {
        total_minutes
    } else {
        i64::MAX
    });
    let total_chapters = whole(input.get("total_chapters"));
    let current_chapter = whole(input.get("current_chapter")).min(if total_chapters > 0 {
        total_chapters
    } else {
        i64::MAX
    });
    let raw = if mode == "minutes" && total_minutes > 0 {
        minutes_read as f64 / total_minutes as f64 * 100.0
    } else if mode == "chapters" && total_chapters > 0 {
        current_chapter as f64 / total_chapters as f64 * 100.0
    } else {
        js_number(input.get("progress"))
    };
    let progress = if raw.is_finite() {
        raw.round().clamp(0.0, 100.0) as i64
    } else {
        0
    };

    let current = text(existing, "status").unwrap_or_default();
    let previous_reads = whole(existing.and_then(|r| r.get("read_count")));
    let finished = progress >= 100;
    let status = if finished {
        "completed"
    } else if current == "reading" || current == "rereading" {
        current.as_str()
    } else {
        "reading"
    };
    let positive = |n: i64| (n > 0).then_some(n);
    let patch = json!({
        "status": status,
        "progress": progress,
        "started_at": text(existing, "started_at").unwrap_or_else(|| today.to_owned()),
        "finished_at": finished.then_some(today),
        "read_count": if finished && current != "completed" { previous_reads.max(1) } else { previous_reads },
        "paused_at": null,
        "dropped_at": null,
        "progress_mode": mode,
        "total_minutes": positive(total_minutes),
        "minutes_read": (mode == "minutes").then_some(minutes_read),
        "total_chapters": positive(total_chapters),
        "current_chapter": (mode == "chapters").then_some(current_chapter),
    });
    let metadata = (mode == "chapters" && total_chapters > 0).then_some(total_chapters);
    (patch, metadata)
}

/// `mapUserBookRow` de la web.
pub fn map_user_book(row: &Value) -> Value {
    let or = |key: &str, fallback: Value| match row.get(key) {
        Some(Value::Null) | None => fallback,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => fallback,
        Some(Value::String(s)) if s.is_empty() => fallback,
        Some(v) => v.clone(),
    };
    json!({
        "book_id": row.get("book_id").cloned().unwrap_or(Value::Null),
        "status": row.get("status").cloned().unwrap_or(Value::Null),
        "progress": or("progress", json!(0)),
        "score": or("score", Value::Null),
        "notes": or("notes", Value::Null),
        "started_at": or("started_at", Value::Null),
        "finished_at": or("finished_at", Value::Null),
        "read_count": or("read_count", json!(0)),
        "progress_mode": or("progress_mode", json!("percentage")),
        "total_minutes": or("total_minutes", json!(0)),
        "minutes_read": or("minutes_read", json!(0)),
        "total_chapters": or("total_chapters", json!(0)),
        "current_chapter": or("current_chapter", json!(0)),
        "paused_at": or("paused_at", Value::Null),
        "dropped_at": or("dropped_at", Value::Null),
    })
}

pub(crate) fn clean_book_id(raw: &str) -> Result<String, Failure> {
    let id = raw.trim();
    if id.is_empty() || id.len() > 200 || id.chars().any(char::is_control) {
        return Err(Failure::Invalid("Falta el libro."));
    }
    Ok(id.to_owned())
}

pub(crate) struct Session {
    pub(crate) catalog: CatalogClient,
    pub(crate) token: String,
    pub(crate) legacy_id: i64,
    pub(crate) user_id: String,
}

pub(crate) async fn session(
    catalog: Option<CatalogClient>,
    headers: &HeaderMap,
) -> Result<Session, ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(headers)
        .ok_or(Failure::Unauthorized)?
        .to_owned();
    let profile = current_profile(&catalog, &token)
        .await?
        .ok_or(Failure::Unauthorized)?;
    let legacy_id = profile
        .get("legacy_id")
        .and_then(Value::as_i64)
        .ok_or(Failure::Unauthorized)?;
    let user_id = profile
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(Session {
        catalog,
        token,
        legacy_id,
        user_id,
    })
}

async fn existing_row(s: &Session, book_id: &str) -> Result<Option<Value>, Failure> {
    let rows: Vec<Value> = get_json(
        &s.catalog,
        &s.token,
        "/rest/v1/user_books",
        &[
            ("select", EXISTING_FIELDS.to_owned()),
            ("legacy_user_id", format!("eq.{}", s.legacy_id)),
            ("book_id", format!("eq.{book_id}")),
        ],
    )
    .await?;
    Ok(rows.into_iter().next())
}

fn first_saved(rows: Vec<Value>) -> Result<Value, Failure> {
    rows.into_iter().next().ok_or(Failure::Upstream)
}

fn with_owner(mut patch: Value, legacy_id: i64, book_id: &str) -> Value {
    if let Some(object) = patch.as_object_mut() {
        object.insert("legacy_user_id".into(), json!(legacy_id));
        object.insert("book_id".into(), json!(book_id));
    }
    patch
}

fn body_map(body: &Value) -> Result<&Map<String, Value>, Failure> {
    body.as_object()
        .ok_or(Failure::Invalid("Datos no válidos."))
}

pub async fn save_status(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(book_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, ApiError> {
    let status = body_map(&body)?
        .get("status")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let book_id = clean_book_id(&book_id)?;
    if !VALID_STATUSES.contains(&status.as_str()) {
        return Err(Failure::Invalid("El estado seleccionado no es válido.").into());
    }
    let s = session(catalog, &headers).await?;
    let books: Vec<Value> = get_json(
        &s.catalog,
        &s.token,
        "/rest/v1/books",
        &[("select", "id".to_owned()), ("id", format!("eq.{book_id}"))],
    )
    .await?;
    if books.is_empty() {
        return Err(Failure::NotFound("El libro no existe en el catálogo.").into());
    }
    let existing = existing_row(&s, &book_id).await?;
    let patch = build_status_patch(existing.as_ref(), &status, &today_utc());
    let select = [("select", SAVED_FIELDS.to_owned())];
    let rows: Vec<Value> = match existing
        .as_ref()
        .and_then(|row| row.get("id"))
        .and_then(Value::as_i64)
    {
        Some(id) => {
            send_json(
                &s.catalog,
                &s.token,
                reqwest::Method::PATCH,
                "/rest/v1/user_books",
                &[select[0].clone(), ("id", format!("eq.{id}"))],
                Some((&patch, RETURN)),
            )
            .await?
        }
        None => {
            send_json(
                &s.catalog,
                &s.token,
                reqwest::Method::POST,
                "/rest/v1/user_books",
                &select,
                Some((&with_owner(patch, s.legacy_id, &book_id), RETURN)),
            )
            .await?
        }
    };
    let saved = first_saved(rows)?;
    Ok(private(json!({"ok": true, "item": map_user_book(&saved)})))
}

pub async fn save_progress(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(book_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, ApiError> {
    body_map(&body)?;
    let book_id = clean_book_id(&book_id)?;
    let s = session(catalog, &headers).await?;
    let existing = existing_row(&s, &book_id).await?;
    let today = today_utc();
    let (patch, chapters) = build_progress_patch(existing.as_ref(), &body, &today);
    let rows: Vec<Value> = send_json(
        &s.catalog,
        &s.token,
        reqwest::Method::POST,
        "/rest/v1/user_books",
        &[
            ("select", SAVED_FIELDS.to_owned()),
            ("on_conflict", "legacy_user_id,book_id".to_owned()),
        ],
        Some((
            &with_owner(patch, s.legacy_id, &book_id),
            "resolution=merge-duplicates,return=representation",
        )),
    )
    .await?;
    let saved = first_saved(rows)?;
    if let Some(total) = chapters {
        let metadata = json!({
            "book_id": book_id,
            "total_chapters": total,
            "updated_by": (!s.user_id.is_empty()).then_some(s.user_id.as_str()),
            "updated_at": now_utc_iso(),
        });
        let _: Value = send_json(
            &s.catalog,
            &s.token,
            reqwest::Method::POST,
            "/rest/v1/book_reading_metadata",
            &[("on_conflict", "book_id".to_owned())],
            Some((
                &metadata,
                "resolution=merge-duplicates,return=representation",
            )),
        )
        .await
        .map_err(|_| {
            Failure::Invalid(
                "El progreso se guardó, pero no se pudo guardar el total de capítulos.",
            )
        })?;
    }
    Ok(private(json!({"ok": true, "item": map_user_book(&saved)})))
}

pub async fn save_score(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(book_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, ApiError> {
    let score = js_number(body_map(&body)?.get("score"));
    let book_id = clean_book_id(&book_id)?;
    if !(1.0..=5.0).contains(&score) {
        return Err(Failure::Invalid("No se pudo guardar la puntuación.").into());
    }
    let s = session(catalog, &headers).await?;
    let rows: Vec<Value> = send_json(
        &s.catalog,
        &s.token,
        reqwest::Method::PATCH,
        "/rest/v1/user_books",
        &[
            ("select", SAVED_FIELDS.to_owned()),
            ("legacy_user_id", format!("eq.{}", s.legacy_id)),
            ("book_id", format!("eq.{book_id}")),
        ],
        Some((&json!({"score": score}), RETURN)),
    )
    .await?;
    let saved = rows
        .into_iter()
        .next()
        .ok_or(Failure::NotFound("El libro no está en tu biblioteca."))?;
    Ok(private(json!({"ok": true, "item": map_user_book(&saved)})))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-12-21";

    #[test]
    fn civil_dates_match_javascript_iso_dates() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(11_016), "2000-02-29");
        assert_eq!(civil_date(20_808), "2026-12-21");
        assert_eq!(civil_date(-1), "1969-12-31");
    }

    #[test]
    fn status_transitions_follow_the_web() {
        let existing = json!({"status": "completed", "progress": 100, "started_at": "2026-01-01",
            "finished_at": "2026-02-01", "read_count": 1});
        let p = build_status_patch(Some(&existing), "reading", TODAY);
        assert_eq!(p["progress"], 0);
        assert_eq!(p["started_at"], "2026-01-01");
        assert_eq!(p["finished_at"], Value::Null);

        let p = build_status_patch(Some(&existing), "rereading", TODAY);
        assert_eq!(
            (p["read_count"].clone(), p["started_at"].clone()),
            (json!(2), json!(TODAY))
        );
        let again = build_status_patch(
            Some(&json!({"status": "rereading", "read_count": 2})),
            "rereading",
            TODAY,
        );
        assert_eq!(again["read_count"], 2);

        let p = build_status_patch(None, "completed", TODAY);
        assert_eq!(
            p,
            json!({"status": "completed", "progress": 100, "started_at": TODAY,
            "finished_at": TODAY, "read_count": 1, "paused_at": null, "dropped_at": null})
        );
        let p = build_status_patch(Some(&existing), "completed", TODAY);
        assert_eq!(p["read_count"], 1, "volver a completar no suma lecturas");

        let p = build_status_patch(
            Some(&json!({"status": "reading", "progress": 40, "started_at": "2026-12-01"})),
            "paused",
            TODAY,
        );
        assert_eq!(
            (p["progress"].clone(), p["paused_at"].clone()),
            (json!(40), json!(TODAY))
        );
        let p = build_status_patch(
            Some(&json!({"status": "reading", "progress": 40, "started_at": "2026-12-01"})),
            "dropped",
            TODAY,
        );
        assert_eq!(
            (p["started_at"].clone(), p["dropped_at"].clone()),
            (json!("2026-12-01"), json!(TODAY))
        );
        let p = build_status_patch(Some(&existing), "planned", TODAY);
        assert_eq!(
            (p["progress"].clone(), p["started_at"].clone()),
            (json!(0), Value::Null)
        );
    }

    #[test]
    fn progress_modes_follow_the_web() {
        let (p, meta) = build_progress_patch(None, &json!({"progress": "42.6"}), TODAY);
        assert_eq!(
            (
                p["status"].clone(),
                p["progress"].clone(),
                p["started_at"].clone()
            ),
            (json!("reading"), json!(43), json!(TODAY))
        );
        assert_eq!(meta, None);

        let (p, _) = build_progress_patch(
            None,
            &json!({"progress_mode": "minutes", "total_minutes": 200, "minutes_read": 500}),
            TODAY,
        );
        assert_eq!(
            (
                p["progress"].clone(),
                p["minutes_read"].clone(),
                p["status"].clone()
            ),
            (json!(100), json!(200), json!("completed"))
        );
        assert_eq!(p["finished_at"], TODAY);
        assert_eq!(p["read_count"], 1);

        let existing = json!({"status": "rereading", "started_at": "2026-12-01", "read_count": 2});
        let (p, meta) = build_progress_patch(
            Some(&existing),
            &json!({"progress_mode": "chapters", "total_chapters": 20, "current_chapter": 5}),
            TODAY,
        );
        assert_eq!(
            (
                p["progress"].clone(),
                p["status"].clone(),
                p["started_at"].clone()
            ),
            (json!(25), json!("rereading"), json!("2026-12-01"))
        );
        assert_eq!(
            (p["current_chapter"].clone(), p["minutes_read"].clone()),
            (json!(5), Value::Null)
        );
        assert_eq!(meta, Some(20));

        let (p, _) = build_progress_patch(
            None,
            &json!({"progress": "texto", "progress_mode": "otro"}),
            TODAY,
        );
        assert_eq!(
            (p["progress"].clone(), p["progress_mode"].clone()),
            (json!(0), json!("percentage"))
        );
        let (p, _) = build_progress_patch(None, &json!({"progress": -30}), TODAY);
        assert_eq!(p["progress"], 0);
    }

    #[test]
    fn saved_rows_are_mapped_like_the_web() {
        let mapped = map_user_book(
            &json!({"book_id": "b", "status": "reading", "progress": 0, "score": null, "notes": ""}),
        );
        assert_eq!(mapped["progress"], 0);
        assert_eq!(mapped["progress_mode"], "percentage");
        assert_eq!(mapped["notes"], Value::Null);
    }
}
