//! Alta, edición, importación y borrado de libros del catálogo.

use axum::Router;

use crate::CatalogClient;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
}
