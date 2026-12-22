//! Ficha del libro, sagas, descubrimiento y autores.

use axum::Router;

use crate::CatalogClient;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
}
