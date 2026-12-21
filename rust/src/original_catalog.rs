//! The existing React catalog contract, separate from the reduced SSR demo.
use crate::{ApiError, CatalogClient, api_error};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct OriginalCatalogQuery {
    #[serde(default = "crate::first_page")]
    page: u32,
    #[serde(default = "crate::page_size")]
    page_size: u32,
    #[serde(default)]
    search: String,
    #[serde(default)]
    genres: String,
    #[serde(default)]
    genre_mode: String,
    #[serde(default)]
    year: String,
    #[serde(default)]
    book_id: String,
}

// Explicit fields selected by catalog_books_page; never flatten an upstream row.
// Document references already belong to this approved public RPC. Files and
// their access policies are unchanged; the reduced demo still excludes them.
#[derive(Deserialize, Serialize)]
struct OriginalBook {
    id: String,
    title: String,
    author: String,
    synopsis: Option<String>,
    cover: Option<String>,
    genre: Option<String>,
    year: Option<String>,
    pages: Option<i64>,
    publisher: Option<String>,
    language: Option<String>,
    isbn: Option<String>,
    saga_name: Option<String>,
    saga_number: Option<serde_json::Number>,
    saga_key: Option<String>,
    hero_color: Option<String>,
    pdf_file: Option<String>,
    epub_file: Option<String>,
    review_status: String,
    created_at: Option<String>,
    themes: Vec<String>,
    aesthetics: Vec<String>,
    audiences: Vec<String>,
}

#[derive(Deserialize)]
struct OriginalPage {
    books: Vec<OriginalBook>,
    total: u64,
}

pub(super) async fn books(
    State(catalog): State<Option<CatalogClient>>,
    Query(query): Query<OriginalCatalogQuery>,
) -> Result<Json<Value>, ApiError> {
    let genres: Vec<&str> = query
        .genres
        .split('|')
        .map(str::trim)
        .filter(|genre| !genre.is_empty())
        .collect();
    if !(1..=10_000).contains(&query.page)
        || !(1..=60).contains(&query.page_size)
        || query.search.chars().count() > 160
        || genres.len() > 8
        || genres.iter().any(|genre| genre.chars().count() > 100)
        || query.year.chars().count() > 32
        || query.book_id.chars().count() > 160
    {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Los parámetros del catálogo superan los límites permitidos.",
        ));
    }
    let catalog = catalog.ok_or_else(|| {
        api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Configura la conexión con el catálogo.",
        )
    })?;
    let failure = || {
        api_error(
            StatusCode::BAD_GATEWAY,
            "No se pudieron obtener los libros.",
        )
    };
    let search = query.search.trim();
    let year = query.year.trim();
    let book_id = query.book_id.trim();
    let mut response = catalog
        .client
        .post(&catalog.endpoint)
        .header("apikey", &catalog.publishable_key)
        .json(&json!({
            "p_page":query.page, "p_page_size":query.page_size,
            "p_search":if search.is_empty() { Value::Null } else { json!(search) },
            "p_genres":genres,
            "p_genre_mode":if query.genre_mode == "all" { "all" } else { "any" },
            "p_year":if year.is_empty() { Value::Null } else { json!(year) },
            "p_book_id":if book_id.is_empty() { Value::Null } else { json!(book_id) }
        }))
        .send()
        .await
        .map_err(|_| failure())?
        .error_for_status()
        .map_err(|_| failure())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| failure())? {
        if bytes.len() + chunk.len() > 2_000_000 {
            return Err(failure());
        }
        bytes.extend_from_slice(&chunk);
    }
    let data: OriginalPage = serde_json::from_slice(&bytes).map_err(|_| failure())?;
    if data
        .books
        .iter()
        .any(|book| book.review_status != "approved")
    {
        return Err(failure());
    }
    Ok(Json(json!({
        "ok":true, "books":data.books, "total":data.total, "page":query.page,
        "page_size":query.page_size, "total_pages":data.total.div_ceil(u64::from(query.page_size))
    })))
}
