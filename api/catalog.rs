use librelula_web::{api_routes, public_catalog_client};
use tower::ServiceBuilder;
use vercel_runtime::{Error, axum::VercelLayer};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // These are the existing PUBLIC frontend variables, available to Preview.
    // No user tokens or privileged keys are accepted by this catalog function.
    let url = std::env::var("VITE_SUPABASE_URL").ok();
    let key = std::env::var("VITE_SUPABASE_ANON_KEY").ok();
    let catalog = match (url, key) {
        (Some(url), Some(key)) => public_catalog_client(&url, &key).ok(),
        _ => None,
    };
    let service = ServiceBuilder::new()
        .layer(VercelLayer::new())
        .service(api_routes(catalog));
    vercel_runtime::run(service).await
}
