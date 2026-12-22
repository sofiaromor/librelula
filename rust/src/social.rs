//! Amigos, conexiones y notificaciones.

use axum::Router;

use crate::CatalogClient;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
}
