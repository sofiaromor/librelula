use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn unconfigured_catalog_reports_unavailable_instead_of_fake_books() {
    let response = librelula_web::app()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("Librélula"));
    assert!(html.contains("Configura la conexión"));
}

#[tokio::test]
async fn catalog_forwards_search_and_paging_but_never_returns_document_fields() {
    use axum::{Json, Router, routing::post};
    use serde_json::{Value, json};
    let upstream = Router::new().route(
        "/rest/v1/rpc/catalog_books_page",
        post(|Json(body): Json<Value>| async move {
            assert_eq!(body["p_page"], 2);
            assert_eq!(body["p_page_size"], 12);
            assert_eq!(body["p_search"], "mar");
            Json(json!({"total":40,"books":[{
                "id":"42", "title":"El mar de prueba", "author":"Autora de prueba",
                "cover":"https://example.org/cover.jpg", "year":"2025",
                "pdf_file":"private.pdf", "epub_file":"private.epub"
            }]}))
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
                .uri("/api/books?search=mar&page=2&page_size=12")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(data["books"][0]["title"], "El mar de prueba");
    assert_eq!(data["total_pages"], 4);
    assert!(data["books"][0].get("pdf_file").is_none());
    assert!(data["books"][0].get("epub_file").is_none());
    server.abort();
}

#[tokio::test]
async fn invalid_pagination_is_rejected_before_contacting_the_database() {
    for query in ["page=0", "page=10001", "page_size=0", "page_size=61"] {
        let response = librelula_web::app()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/books?{query}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "query: {query}");
    }
}

#[tokio::test]
async fn rendered_catalog_escapes_titles_and_keeps_search_in_pagination() {
    use axum::{Json, Router, routing::post};
    use serde_json::json;
    let upstream = Router::new().route(
        "/rest/v1/rpc/catalog_books_page",
        post(|| async {
            Json(json!({"total":25,"books":[{
                "id":"42", "title":"<script>alert(1)</script>", "author":"Autora & amiga",
                "cover":"javascript:alert(1)", "genre":"Fantasía", "year":"2025"
            }]}))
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
                .uri("/?search=mar")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(html.contains("&lt;script&gt;"));
    assert!(!html.contains("<script>"));
    assert!(!html.contains("javascript:"));
    assert!(html.contains("search=mar"));
    assert!(html.contains("page=2"));
    assert!(html.contains("25 libros"));
    assert!(html.contains("name=\"search\""));
    server.abort();
}

#[tokio::test]
async fn health_check_needs_no_database_and_has_browser_security_headers() {
    let response = librelula_web::app()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    assert!(
        response.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("script-src 'none'")
    );
    assert_eq!(response.headers()["cache-control"], "no-store");
}
