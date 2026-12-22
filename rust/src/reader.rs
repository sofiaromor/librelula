//! Actividad de Inicio, lector de ebooks y lomos personales.

use axum::Router;

use crate::CatalogClient;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
}
