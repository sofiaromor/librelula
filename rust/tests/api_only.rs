use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use tower::ServiceExt;

#[tokio::test]
async fn function_router_exposes_api_without_intercepting_the_frontend() {
    for (path, status) in [
        ("/", StatusCode::NOT_FOUND),
        ("/assets/main.js", StatusCode::NOT_FOUND),
        ("/images/librelula.png", StatusCode::NOT_FOUND),
        ("/health", StatusCode::OK),
        ("/api/catalog/books", StatusCode::SERVICE_UNAVAILABLE),
        ("/api/catalog/filters", StatusCode::SERVICE_UNAVAILABLE),
    ] {
        let response = librelula_web::api_routes(None)
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), status, "path: {path}");
    }
}
