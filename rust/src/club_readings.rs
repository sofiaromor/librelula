//! Crear un club y cambiar su lectura: `createReadingClub`, `startClubReading`
//! y `finishClubReading` de `frontend/src/lib/clubsApi.js`.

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
    club_admin::{MEETINGS, date, limited},
    club_writes::{club, count, failure, rpc, send, text, user_id},
    clubs_hub::CLUB_FIELDS,
    session::{Failure, bearer_token, private, unconfigured},
};

const CLUBS: &str = "/rest/v1/reading_clubs";

type Reply = Result<Response, ApiError>;
type Catalog = State<Option<CatalogClient>>;

/// Capítulos numerados. Sin una cantidad válida son 10, como en la web.
fn chapters(body: &Value, max: f64) -> Vec<Value> {
    let total = match count(body.get("chapter_count"), 0.0, max) {
        0 => 10,
        total => total,
    };
    (1..=total)
        .map(|n| json!({"title": format!("Capítulo {n}"), "end_page": null}))
        .collect()
}

/// `POST /api/me/clubs`. Si no se pueden preparar los capítulos, se borra el
/// club recién creado para no dejarlo a medias.
pub async fn create_club(
    State(catalog): Catalog,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let name = text(&body, "name");
    if !(3..=80).contains(&name.chars().count()) {
        return Err(
            Failure::Invalid("El nombre del club debe tener entre 3 y 80 caracteres.").into(),
        );
    }
    let visibility = text(&body, "visibility");
    if !["public", "private"].contains(&visibility) {
        return Err(Failure::Invalid("La visibilidad no es válida.").into());
    }
    let book = limited(&body, "book_id", 200)?;
    if book.is_empty() {
        return Err(Failure::Invalid("Escoge el libro con el que empezará el club.").into());
    }
    let description = limited(&body, "description", 5000)?;
    let meeting = date(&body, "next_meeting_at")?;
    let user = user_id(&catalog, token).await?;

    let row = json!({
        "owner_id": user,
        "name": name,
        "description": description,
        "visibility": visibility,
        "current_book_id": book,
        "next_meeting_at": meeting,
    });
    let select = [("select", CLUB_FIELDS.to_owned())];
    let created = send(&catalog, token, Method::POST, CLUBS, &select, Some(&row))
        .await?
        .map_err(|error| match error.get("code").and_then(Value::as_str) {
            Some("23503") => Failure::Invalid("Elige un libro válido del catálogo."),
            _ => failure(&error),
        })?;
    let created = created.get(0).cloned().ok_or(Failure::Upstream)?;
    let id = created
        .get("id")
        .and_then(Value::as_i64)
        .ok_or(Failure::Upstream)?;

    let args = json!({"p_club_id": id, "p_chapters": chapters(&body, 80.0)});
    if let Err(error) = rpc(&catalog, token, "replace_reading_club_chapters", args).await {
        let mine = [
            ("select", "id".to_owned()),
            ("id", format!("eq.{id}")),
            ("owner_id", format!("eq.{user}")),
        ];
        let _ = send(&catalog, token, Method::DELETE, CLUBS, &mine, None).await;
        return Err(error.into());
    }
    if let Some(starts_at) = meeting {
        let first = json!({"club_id": id, "title": "Primera reunión", "starts_at": starts_at, "created_by": user});
        // Como en la web, el club ya está creado: un fallo aquí no lo deshace.
        let select = [("select", "id".to_owned())];
        let _ = send(
            &catalog,
            token,
            Method::POST,
            MEETINGS,
            &select,
            Some(&first),
        )
        .await;
    }
    Ok(private(json!({"ok": true, "club": created})))
}

async fn reading(catalog: &CatalogClient, token: &str, name: &str, args: Value) -> Reply {
    let id = rpc(catalog, token, name, args)
        .await?
        .as_i64()
        .ok_or(Failure::Upstream)?;
    Ok(private(json!({"ok": true, "reading_id": id})))
}

/// `POST /api/me/clubs/{club_id}/start-reading`.
pub async fn start_reading(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let book = limited(&body, "book_id", 200)?;
    if book.is_empty() {
        return Err(
            Failure::Invalid("Elige el libro con el que empezará la nueva lectura.").into(),
        );
    }
    let args = json!({"p_club_id": id, "p_book_id": book, "p_chapters": chapters(&body, 160.0)});
    reading(&catalog, token, "start_reading_club_book", args).await
}

/// `POST /api/me/clubs/{club_id}/finish-reading`: archiva la lectura actual y,
/// si llega un libro, empieza la siguiente.
pub async fn finish_reading(
    State(catalog): Catalog,
    Path(club_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Reply {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let id = club(&club_id)?;
    let next = Some(limited(&body, "next_book_id", 200)?).filter(|book| !book.is_empty());
    let list = next.map_or_else(Vec::new, |_| chapters(&body, 160.0));
    let args = json!({"p_club_id": id, "p_next_book_id": next, "p_next_chapters": list});
    reading(&catalog, token, "finish_reading_club_book", args).await
}
