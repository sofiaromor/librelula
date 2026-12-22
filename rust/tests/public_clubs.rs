use axum::{
    Json, Router,
    body::Body,
    extract::RawQuery,
    http::{Request, StatusCode},
    routing::get,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

async fn call(app: Router) -> (StatusCode, Value) {
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/clubs/public")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn serve(upstream: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    (format!("http://{address}"), server)
}

#[tokio::test]
async fn public_directory_matches_discover_query_and_hides_private_data() {
    let queries = Arc::new(Mutex::new(Vec::<String>::new()));
    let (clubs_log, books_log) = (queries.clone(), queries.clone());
    let upstream = Router::new()
        .route(
            "/rest/v1/reading_clubs",
            get(move |RawQuery(query): RawQuery| async move {
                clubs_log.lock().unwrap().push(query.unwrap_or_default());
                Json(json!([
                    {"id": 2, "name": "Club de noche", "description": "Terror", "visibility": "public",
                     "current_book_id": 7, "banner_url": null, "icon_url": null, "accent_color": "#335",
                     "next_meeting_at": "2026-12-30T19:00:00+00:00", "meeting_label": "Jueves",
                     "created_at": "2026-12-01T10:00:00+00:00", "invite_code": "SECRETO", "owner_id": "u-1"},
                    {"id": 3, "name": "Privado", "visibility": "private", "current_book_id": null}
                ]))
            }),
        )
        .route(
            "/rest/v1/books",
            get(move |RawQuery(query): RawQuery| async move {
                books_log.lock().unwrap().push(query.unwrap_or_default());
                Json(json!([{"id": 7, "title": "Drácula", "author": "Bram Stoker", "cover": "c.jpg"}]))
            }),
        );
    let (base, server) = serve(upstream).await;
    let client = librelula_web::CatalogClient::new(&base, "sb_publishable_test").unwrap();
    let (status, data) = call(librelula_web::app_with_catalog(client)).await;
    server.abort();

    assert_eq!(status, StatusCode::OK);
    assert_eq!(data["ok"], json!(true));
    let clubs = data["clubs"].as_array().unwrap();
    assert_eq!(clubs.len(), 1, "un club privado nunca se publica");
    assert_eq!(clubs[0]["name"], "Club de noche");
    assert_eq!(clubs[0]["current_book"]["title"], "Drácula");
    let text = data.to_string();
    assert!(
        !text.contains("SECRETO") && !text.contains("invite_code") && !text.contains("owner_id")
    );

    let queries = queries.lock().unwrap();
    assert!(queries[0].contains("visibility=eq.public"));
    assert!(queries[0].contains("order=created_at.desc"));
    assert!(queries[0].contains("limit=18"));
    assert!(!queries[0].contains("invite_code"));
    assert!(queries[1].contains("id=in.%287%29") || queries[1].contains("id=in.(7)"));
}

#[tokio::test]
async fn unconfigured_clubs_fail_closed() {
    let (status, _) = call(librelula_web::app()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn upstream_errors_do_not_expose_provider_details() {
    let upstream = Router::new().route(
        "/rest/v1/reading_clubs",
        get(|| async {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "permission denied for table secret",
            )
        }),
    );
    let (base, server) = serve(upstream).await;
    let client = librelula_web::CatalogClient::new(&base, "sb_publishable_test").unwrap();
    let (status, data) = call(librelula_web::app_with_catalog(client)).await;
    server.abort();
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(!data.to_string().contains("permission"));
}
