use axum::{
    Json, Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode},
    routing::post,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

// Synthetic approved metadata for tests; never used by the real application.
fn book() -> Value {
    json!({
        "id":"test-original-book", "title":"Libro de prueba", "author":"Autora de prueba",
        "synopsis":"Sinopsis de prueba", "cover":"https://example.test/cover.jpg",
        "genre":"[Fantasía, Romance]", "year":"2026", "pages":320,
        "publisher":"Editorial de prueba", "language":"es", "isbn":"test-isbn",
        "saga_name":"Saga de prueba", "saga_number":1.5, "saga_key":"test-saga",
        "hero_color":"#abbccd", "pdf_file":"test/doc.pdf", "epub_file":"test/doc.epub",
        "review_status":"approved", "created_at":"2026-01-01T00:00:00Z",
        "themes":["Prueba"], "aesthetics":[], "audiences":["Adulto"]
    })
}

#[tokio::test]
async fn original_catalog_preserves_metadata_and_pagination() {
    let upstream = Router::new().route("/rest/v1/rpc/catalog_books_page", post(|headers: HeaderMap, Json(query): Json<Value>| async move {
        assert_eq!(headers.get("apikey").unwrap(), "sb_publishable_test");
        assert!(headers.get("authorization").is_none());
        assert_eq!(query, json!({"p_page":3,"p_page_size":2,"p_search":"mar","p_genres":[],"p_genre_mode":"any","p_year":null,"p_book_id":null}));
        let mut record = book();
        record["private_provider_note"] = json!("must never propagate");
        Json(json!({"books":[record],"total":5}))
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    let response = librelula_web::app_with_catalog(client)
        .oneshot(
            Request::builder()
                .uri("/api/catalog/books?page=3&page_size=2&search=%20mar%20")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        data,
        json!({"ok":true,"books":[book()],"total":5,"page":3,"page_size":2,"total_pages":3})
    );
    server.abort();
}

#[tokio::test]
async fn original_catalog_forwards_genres_year_and_book_selection() {
    let upstream = Router::new().route("/rest/v1/rpc/catalog_books_page", post(|Json(query): Json<Value>| async move {
        assert_eq!(query, json!({"p_page":1,"p_page_size":24,"p_search":null,"p_genres":["Fantasía","Romance"],"p_genre_mode":"all","p_year":"2026","p_book_id":"book-42"}));
        Json(json!({"books":[],"total":0}))
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    let response = librelula_web::app_with_catalog(client).oneshot(Request::builder()
        .uri("/api/catalog/books?genres=%20Fantas%C3%ADa%20%7C%20Romance%20&genre_mode=all&year=%202026%20&book_id=%20book-42%20").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        data,
        json!({"ok":true,"books":[],"total":0,"page":1,"page_size":24,"total_pages":0})
    );
    server.abort();
}

#[tokio::test]
async fn invalid_catalog_queries_are_rejected_before_upstream_access() {
    let queries = vec![
        "page=0".to_owned(),
        "page=10001".to_owned(),
        "page=-1".to_owned(),
        "page_size=0".to_owned(),
        "page_size=61".to_owned(),
        format!("search={}", "x".repeat(161)),
        "genres=a|b|c|d|e|f|g|h|i".to_owned(),
        format!("genres={}", "x".repeat(101)),
        format!("year={}", "x".repeat(33)),
        format!("book_id={}", "x".repeat(161)),
    ];
    for query in queries {
        let response = librelula_web::app()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/catalog/books?{query}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "query: {query}");
    }
}

#[tokio::test]
async fn original_catalog_never_propagates_unapproved_records() {
    let upstream = Router::new().route(
        "/rest/v1/rpc/catalog_books_page",
        post(|| async {
            let mut record = book();
            record["review_status"] = json!("pending");
            Json(json!({"books":[record],"total":1}))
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
                .uri("/api/catalog/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"error":"No se pudieron obtener los libros."})
    );
    server.abort();
}

#[tokio::test]
async fn original_catalog_fails_closed_without_configuration() {
    let response = librelula_web::app()
        .oneshot(
            Request::builder()
                .uri("/api/catalog/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn invalid_upstream_catalog_responses_are_sanitized_errors() {
    for (status, body) in [
        (StatusCode::FORBIDDEN, "private upstream details".to_owned()),
        (StatusCode::FOUND, "redirect is not followed".to_owned()),
        (StatusCode::OK, "not json".to_owned()),
        (StatusCode::OK, json!({"books":[],"total":-1}).to_string()),
        (
            StatusCode::OK,
            json!({"books":[{"id":"incomplete"}],"total":1}).to_string(),
        ),
        (
            StatusCode::OK,
            format!("{}{{\"books\":[],\"total\":0}}", " ".repeat(2_000_001)),
        ),
    ] {
        let upstream = Router::new().route(
            "/rest/v1/rpc/catalog_books_page",
            post(move || {
                let body = body.clone();
                async move { (status, body) }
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
                    .uri("/api/catalog/books")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({"error":"No se pudieron obtener los libros."})
        );
        server.abort();
    }
}
