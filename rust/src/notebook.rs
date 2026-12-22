//! Post-its, mis reseñas y propuestas de libros.

use axum::Router;

use crate::CatalogClient;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
}
