use librelula_web::{app, app_with_catalog, original_site_app, public_catalog_client};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = match (
        std::env::var("SUPABASE_URL"),
        std::env::var("SUPABASE_PUBLISHABLE_KEY"),
    ) {
        (Ok(url), Ok(key)) => Some(public_catalog_client(&url, &key)?),
        (Err(_), Err(_)) => {
            eprintln!(
                "Catálogo sin configurar: la página explicará el error, sin inventar libros."
            );
            None
        }
        _ => return Err("Configura SUPABASE_URL y SUPABASE_PUBLISHABLE_KEY juntas.".into()),
    };
    let (router, mode) = match (
        std::env::var("LIBRELULA_FRONTEND_DIR"),
        std::env::var("LIBRELULA_IMAGES_DIR"),
    ) {
        (Ok(build), Ok(images)) => (
            original_site_app(
                catalog,
                std::path::Path::new(&build),
                std::path::Path::new(&images),
            )?,
            "interfaz original; funciones React/Supabase conservadas",
        ),
        (Err(_), Err(_)) => (
            catalog.map(app_with_catalog).unwrap_or_else(app),
            "demo Rust de solo lectura",
        ),
        _ => return Err("Configura LIBRELULA_FRONTEND_DIR y LIBRELULA_IMAGES_DIR juntas.".into()),
    };
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "3210".to_owned())
        .parse()?;
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await?;
    println!("Librélula Rust: http://{} ({mode})", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}
