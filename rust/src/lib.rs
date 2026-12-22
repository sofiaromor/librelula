use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::Html,
    routing::{delete, get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod club_admin;
mod club_detail;
mod club_readings;
mod club_writes;
mod clubs;
mod clubs_hub;
mod collections;
mod editor;
mod explore;
mod home;
mod library_writes;
mod notebook;
mod original_catalog;
mod profile;
mod reader;
mod review_read;
mod reviews;
mod session;
mod social;
mod ui;

pub fn original_site_app(
    catalog: Option<CatalogClient>,
    build_dir: &std::path::Path,
    images_dir: &std::path::Path,
) -> std::io::Result<Router> {
    use tower_http::services::{ServeDir, ServeFile};
    if !build_dir.join("index.html").is_file()
        || !build_dir.join("assets").is_dir()
        || !images_dir.is_dir()
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Falta el build original o su carpeta de imágenes; no se sustituirá por la demo.",
        ));
    }
    Ok(Router::new()
        .route_service("/", ServeFile::new(build_dir.join("index.html")))
        .route("/index.php", get(original_entry_redirect))
        .route("/librelula/index.php", get(original_entry_redirect))
        .nest_service(
            "/assets",
            ServeDir::new(build_dir.join("assets")).append_index_html_on_directories(false),
        )
        .nest_service(
            "/images",
            ServeDir::new(images_dir).append_index_html_on_directories(false),
        )
        .nest_service(
            "/librelula/images/covers",
            ServeDir::new(images_dir.join("covers")).append_index_html_on_directories(false),
        )
        .merge(api_routes(catalog))
        .layer(axum::middleware::from_fn(original_headers)))
}

async fn original_entry_redirect(uri: axum::http::Uri) -> axum::response::Redirect {
    let target = uri
        .query()
        .map(|query| format!("/?{query}"))
        .unwrap_or_else(|| "/".to_owned());
    axum::response::Redirect::temporary(&target)
}

#[derive(Clone)]
pub struct CatalogClient {
    client: reqwest::Client,
    endpoint: String,
    rest_base: String,
    filters_endpoint: String,
    publishable_key: String,
}

impl CatalogClient {
    pub fn new(base_url: &str, publishable_key: &str) -> Result<Self, reqwest::Error> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(12))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            endpoint: format!(
                "{}/rest/v1/rpc/catalog_books_page",
                base_url.trim_end_matches('/')
            ),
            rest_base: base_url.trim_end_matches('/').to_owned(),
            publishable_key: publishable_key.to_owned(),
            filters_endpoint: format!(
                "{}/rest/v1/rpc/catalog_filter_options",
                base_url.trim_end_matches('/')
            ),
        })
    }
}

/// Validate deployment configuration without accepting privileged keys.
pub fn public_catalog_client(url: &str, key: &str) -> Result<CatalogClient, &'static str> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "URL pública de catálogo inválida.")?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.path() != "/"
        || !key.starts_with("sb_publishable_")
    {
        return Err("El catálogo requiere una URL HTTPS de proyecto y una clave publicable.");
    }
    CatalogClient::new(url, key).map_err(|_| "No se pudo configurar el catálogo.")
}

pub fn app_with_catalog(catalog: CatalogClient) -> Router {
    routes(Some(catalog))
}

pub fn app() -> Router {
    routes(None)
}

fn routes(catalog: Option<CatalogClient>) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/app.css", get(stylesheet))
        .layer(axum::middleware::from_fn(security_headers))
        .with_state(catalog.clone())
        .merge(api_routes(catalog))
}

/// API-only router for native serverless adapters; never serves the frontend.
pub fn api_routes(catalog: Option<CatalogClient>) -> Router {
    Router::new()
        .route("/api/books", get(books))
        .route("/api/catalog/books", get(original_catalog::books))
        .route("/api/catalog/filters", get(catalog_filters))
        .route("/api/me", get(session::me))
        .route(
            "/api/books/{book_id}/reviews",
            get(review_read::book_reviews),
        )
        .route("/api/me/home", get(home::home))
        .route("/api/me/library", get(session::my_library))
        .route("/api/me/library/{book_id}", delete(reviews::remove_book))
        .route(
            "/api/me/reviews/{book_id}",
            put(reviews::save_review).delete(reviews::delete_review),
        )
        .route(
            "/api/me/library/{book_id}/status",
            put(library_writes::save_status),
        )
        .route(
            "/api/me/library/{book_id}/progress",
            put(library_writes::save_progress),
        )
        .route(
            "/api/me/library/{book_id}/score",
            put(library_writes::save_score),
        )
        .route("/api/clubs/public", get(clubs::public_clubs))
        .route(
            "/api/me/clubs",
            get(clubs_hub::clubs_hub).post(club_readings::create_club),
        )
        .route(
            "/api/me/clubs/{club_id}/start-reading",
            post(club_readings::start_reading),
        )
        .route(
            "/api/me/clubs/{club_id}/finish-reading",
            post(club_readings::finish_reading),
        )
        .route("/api/me/clubs/join", post(club_writes::join_by_code))
        .route(
            "/api/me/clubs/{club_id}",
            get(club_detail::club_detail).delete(club_admin::delete_club),
        )
        .route(
            "/api/me/clubs/{club_id}/settings",
            put(club_admin::save_settings),
        )
        .route(
            "/api/me/clubs/{club_id}/chapters",
            put(club_admin::save_chapters),
        )
        .route("/api/me/clubs/{club_id}/plan", put(club_admin::save_plan))
        .route(
            "/api/me/clubs/{club_id}/meetings",
            post(club_admin::create_meeting),
        )
        .route(
            "/api/me/clubs/{club_id}/bookmarks",
            post(club_admin::award_bookmark),
        )
        .route(
            "/api/me/clubs/{club_id}/members/{user_id}",
            put(club_admin::set_role).delete(club_admin::remove_member),
        )
        .route(
            "/api/me/club-meetings/{meeting_id}",
            put(club_admin::update_meeting).delete(club_admin::delete_meeting),
        )
        .route(
            "/api/me/club-bookmarks/{bookmark_id}",
            delete(club_admin::revoke_bookmark),
        )
        .route(
            "/api/me/clubs/{club_id}/membership",
            put(club_writes::join).delete(club_writes::leave),
        )
        .route(
            "/api/me/clubs/{club_id}/progress",
            put(club_writes::progress),
        )
        .route("/api/me/clubs/{club_id}/read", put(club_writes::mark_read))
        .route(
            "/api/me/clubs/{club_id}/posts",
            post(club_writes::create_post),
        )
        .route(
            "/api/me/club-posts/{post_id}/reaction",
            post(club_writes::toggle_reaction),
        )
        .route(
            "/api/me/club-posts/{post_id}/moderation",
            put(club_writes::moderate),
        )
        .merge(social::routes())
        .merge(profile::routes())
        .merge(collections::routes())
        .merge(notebook::routes())
        .merge(editor::routes())
        .merge(reader::routes())
        .merge(explore::routes())
        .route(
            "/health",
            get(|| async { Json(json!({"status": "ok", "service": "librelula-rust"})) }),
        )
        .layer(axum::middleware::from_fn(security_headers))
        .with_state(catalog)
}

// Do not apply the demo's script-src 'none' policy to the existing React app.
// Preserve its scripts, inline styles, external providers and document workers.
async fn original_headers(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert("x-content-type-options", "nosniff".parse().unwrap());
    response
        .headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    response
}

#[derive(Clone, Deserialize)]
pub struct CatalogQuery {
    #[serde(default = "first_page")]
    pub page: u32,
    #[serde(default = "page_size")]
    pub page_size: u32,
    #[serde(default)]
    pub search: String,
}

fn first_page() -> u32 {
    1
}
fn page_size() -> u32 {
    24
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Book {
    pub id: Value,
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
    pub genre: Option<String>,
    pub year: Option<Value>,
}

#[derive(Deserialize)]
struct UpstreamPage {
    books: Vec<Book>,
    total: u64,
}

#[derive(Serialize)]
pub struct CatalogPage {
    pub books: Vec<Book>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
    pub total_pages: u64,
}

pub(crate) type ApiError = (StatusCode, Json<Value>);

#[derive(Deserialize, Serialize)]
struct FilterOptions {
    years: Vec<Value>,
    genre_counts: std::collections::BTreeMap<String, u64>,
}

async fn catalog_filters(
    State(catalog): State<Option<CatalogClient>>,
) -> Result<Json<Value>, ApiError> {
    let catalog = catalog.ok_or_else(|| {
        api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Configura la conexión con el catálogo.",
        )
    })?;
    let failure = || {
        api_error(
            StatusCode::BAD_GATEWAY,
            "No se pudieron obtener los filtros del catálogo.",
        )
    };
    let mut response = catalog
        .client
        .post(&catalog.filters_endpoint)
        .header("apikey", &catalog.publishable_key)
        .json(&json!({}))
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
    let data: FilterOptions = serde_json::from_slice(&bytes).map_err(|_| failure())?;
    Ok(Json(
        json!({"ok": true, "years": data.years, "genre_counts": data.genre_counts}),
    ))
}

pub(crate) fn api_error(status: StatusCode, message: &str) -> ApiError {
    (status, Json(json!({"error": message})))
}

async fn load_catalog(
    catalog: Option<&CatalogClient>,
    query: &CatalogQuery,
) -> Result<CatalogPage, ApiError> {
    if !(1..=10_000).contains(&query.page)
        || !(1..=60).contains(&query.page_size)
        || query.search.chars().count() > 160
    {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Usa una página entre 1 y 10000, de 1 a 60 libros y una búsqueda de hasta 160 caracteres.",
        ));
    }
    let catalog = catalog.ok_or_else(|| {
        api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Configura la conexión con el catálogo.",
        )
    })?;
    let upstream_error = || {
        api_error(
            StatusCode::BAD_GATEWAY,
            "No se pudo consultar el catálogo. Inténtalo de nuevo más tarde.",
        )
    };
    let search = query.search.trim();
    let mut response = catalog
        .client
        .post(&catalog.endpoint)
        .header("apikey", &catalog.publishable_key)
        .json(&json!({
            "p_page": query.page,
            "p_page_size": query.page_size,
            "p_search": if search.is_empty() { Value::Null } else { json!(search) },
            "p_genres": [], "p_genre_mode": "any", "p_year": null, "p_book_id": null
        }))
        .send()
        .await
        .map_err(|_| upstream_error())?
        .error_for_status()
        .map_err(|_| upstream_error())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| upstream_error())? {
        if bytes.len() + chunk.len() > 2_000_000 {
            return Err(upstream_error());
        }
        bytes.extend_from_slice(&chunk);
    }
    let data: UpstreamPage = serde_json::from_slice(&bytes).map_err(|_| upstream_error())?;
    Ok(CatalogPage {
        books: data.books,
        total: data.total,
        page: query.page,
        page_size: query.page_size,
        total_pages: data.total.div_ceil(u64::from(query.page_size)),
    })
}

async fn books(
    State(catalog): State<Option<CatalogClient>>,
    Query(query): Query<CatalogQuery>,
) -> Result<Json<CatalogPage>, ApiError> {
    load_catalog(catalog.as_ref(), &query).await.map(Json)
}

async fn home(
    State(catalog): State<Option<CatalogClient>>,
    Query(query): Query<CatalogQuery>,
) -> (StatusCode, Html<String>) {
    match load_catalog(catalog.as_ref(), &query).await {
        Ok(page) => (StatusCode::OK, Html(ui::render(&query, Ok(&page)))),
        Err((status, Json(error))) => (
            status,
            Html(ui::render(
                &query,
                Err(error["error"]
                    .as_str()
                    .unwrap_or("No se pudo consultar el catálogo.")),
            )),
        ),
    }
}

async fn stylesheet() -> ([(&'static str, &'static str); 1], &'static str) {
    (
        [("content-type", "text/css; charset=utf-8")],
        include_str!("../static/app.css"),
    )
}

async fn security_headers(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert("x-content-type-options", "nosniff".parse().unwrap());
    headers.insert("referrer-policy", "no-referrer".parse().unwrap());
    headers.insert("cache-control", "no-store".parse().unwrap());
    headers.insert("content-security-policy", "default-src 'self'; script-src 'none'; style-src 'self'; img-src 'self' https:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'".parse().unwrap());
    response
}
