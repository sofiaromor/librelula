use axum::{
    Json, Router,
    body::Body,
    http::{Request, StatusCode},
    routing::post,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn filter_options_preserve_the_original_frontend_contract() {
    let upstream = Router::new().route(
        "/rest/v1/rpc/catalog_filter_options",
        post(|| async {
            Json(json!({"years":["2026","2025"],"genre_counts":{"Fantasía":8,"Novela negra":3}}))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    let response = librelula_web::app_with_catalog(client)
        .oneshot(
            Request::builder()
                .uri("/api/catalog/filters")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        data,
        json!({"ok":true,"years":["2026","2025"],"genre_counts":{"Fantasía":8,"Novela negra":3}})
    );
    server.abort();
}

#[tokio::test]
async fn unconfigured_filters_fail_closed() {
    let response = librelula_web::app()
        .oneshot(
            Request::builder()
                .uri("/api/catalog/filters")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn upstream_filter_errors_do_not_expose_provider_details() {
    let upstream = Router::new().route(
        "/rest/v1/rpc/catalog_filter_options",
        post(|| async {
            (
                StatusCode::FORBIDDEN,
                "private upstream implementation detail",
            )
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    let response = librelula_web::app_with_catalog(client)
        .oneshot(
            Request::builder()
                .uri("/api/catalog/filters")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(!String::from_utf8_lossy(&body).contains("private upstream"));
    server.abort();
}
