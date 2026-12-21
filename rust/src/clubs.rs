//! Directorio público de clubes de lectura, de solo lectura y sin sesión.
//!
//! Replica la consulta `discoverClubs` de `frontend/src/lib/clubsApi.js` para
//! visitantes anónimos: las políticas RLS de Supabase solo devuelven clubes con
//! `visibility = 'public'`. Nunca expone `invite_code` ni `owner_id`, y no usa
//! RPC reservadas a usuarios autenticados (recuento de miembros, próximas citas).

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

use crate::{ApiError, CatalogClient, api_error};

/// Mismo límite que la pestaña «Descubrir» de la aplicación original.
pub const PUBLIC_CLUBS_LIMIT: u32 = 18;
const CLUB_FIELDS: &str = "id,name,description,visibility,current_book_id,banner_url,icon_url,accent_color,next_meeting_at,meeting_label,created_at";
const BOOK_FIELDS: &str = "id,title,author,cover";
const MAX_BYTES: usize = 1_000_000;

#[derive(Deserialize)]
struct ClubRow {
    id: i64,
    name: String,
    description: Option<String>,
    visibility: String,
    current_book_id: Option<Value>,
    banner_url: Option<String>,
    icon_url: Option<String>,
    accent_color: Option<String>,
    next_meeting_at: Option<String>,
    meeting_label: Option<String>,
    created_at: Option<String>,
}

#[derive(Deserialize, Serialize, Clone)]
struct BookRow {
    id: Value,
    title: Option<String>,
    author: Option<String>,
    cover: Option<String>,
}

#[derive(Serialize)]
struct PublicClub {
    id: i64,
    name: String,
    description: Option<String>,
    banner_url: Option<String>,
    icon_url: Option<String>,
    accent_color: Option<String>,
    next_meeting_at: Option<String>,
    meeting_label: Option<String>,
    created_at: Option<String>,
    current_book: Option<BookRow>,
}

fn book_key(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => Some(number.to_string()),
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        _ => None,
    }
}

/// PostgREST `in.(...)` solo admite identificadores seguros: números o UUID.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

async fn fetch<T: for<'de> Deserialize<'de>>(
    catalog: &CatalogClient,
    table: &str,
    query: &[(&str, String)],
) -> Result<T, ()> {
    let mut response = catalog
        .client
        .get(format!("{}/rest/v1/{table}", catalog.rest_base))
        .header("apikey", &catalog.publishable_key)
        .query(query)
        .send()
        .await
        .map_err(|_| ())?
        .error_for_status()
        .map_err(|_| ())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| ())
}

pub async fn public_clubs(
    State(catalog): State<Option<CatalogClient>>,
) -> Result<Json<Value>, ApiError> {
    let catalog = catalog.ok_or_else(|| {
        api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Configura la conexión con los clubes.",
        )
    })?;
    let failure = || {
        api_error(
            StatusCode::BAD_GATEWAY,
            "No se pudieron obtener los clubes públicos.",
        )
    };
    let rows: Vec<ClubRow> = fetch(
        &catalog,
        "reading_clubs",
        &[
            ("select", CLUB_FIELDS.to_owned()),
            ("visibility", "eq.public".to_owned()),
            ("order", "created_at.desc".to_owned()),
            ("limit", PUBLIC_CLUBS_LIMIT.to_string()),
        ],
    )
    .await
    .map_err(|_| failure())?;
    // Defensa en profundidad: aunque RLS falle, nunca se publica un club privado.
    let rows: Vec<ClubRow> = rows
        .into_iter()
        .filter(|row| row.visibility == "public")
        .take(PUBLIC_CLUBS_LIMIT as usize)
        .collect();

    let mut ids: Vec<String> = rows
        .iter()
        .filter_map(|row| row.current_book_id.as_ref().and_then(book_key))
        .filter(|id| safe_id(id))
        .collect();
    ids.sort();
    ids.dedup();
    let books: BTreeMap<String, BookRow> = if ids.is_empty() {
        BTreeMap::new()
    } else {
        let list: Vec<BookRow> = fetch(
            &catalog,
            "books",
            &[
                ("select", BOOK_FIELDS.to_owned()),
                ("id", format!("in.({})", ids.join(","))),
            ],
        )
        .await
        .map_err(|_| failure())?;
        list.into_iter()
            .filter_map(|book| book_key(&book.id).map(|key| (key, book)))
            .collect()
    };

    let clubs: Vec<PublicClub> = rows
        .into_iter()
        .map(|row| PublicClub {
            current_book: row
                .current_book_id
                .as_ref()
                .and_then(book_key)
                .and_then(|key| books.get(&key).cloned()),
            id: row.id,
            name: row.name,
            description: row.description,
            banner_url: row.banner_url,
            icon_url: row.icon_url,
            accent_color: row.accent_color,
            next_meeting_at: row.next_meeting_at,
            meeting_label: row.meeting_label,
            created_at: row.created_at,
        })
        .collect();
    Ok(Json(json!({"ok": true, "clubs": clubs})))
}
