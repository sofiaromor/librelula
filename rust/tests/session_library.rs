//! Aislamiento entre personas: cada petición ve solo lo que su propio token permite.
use axum::{
    Json, Router,
    body::Body,
    extract::RawQuery,
    http::{HeaderMap, Request, StatusCode},
    response::IntoResponse,
    routing::get,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;

const TOKEN_A: &str = "aaa.bbb.ccc";
const TOKEN_B: &str = "ddd.eee.fff";
const USER_A: &str = "11111111-1111-4111-8111-111111111111";
const USER_B: &str = "22222222-2222-4222-8222-222222222222";

fn who(headers: &HeaderMap) -> Option<&'static str> {
    assert_eq!(
        headers["apikey"], "sb_publishable_test",
        "solo la clave publicable"
    );
    match headers.get("authorization")?.to_str().ok()? {
        v if v == format!("Bearer {TOKEN_A}") => Some("a"),
        v if v == format!("Bearer {TOKEN_B}") => Some("b"),
        _ => None,
    }
}

/// Supabase simulado: aplica RLS según el token, como haría la base real.
fn upstream(calls: Arc<AtomicUsize>) -> Router {
    let (c1, c2, c3) = (calls.clone(), calls.clone(), calls);
    Router::new()
        .route(
            "/auth/v1/user",
            get(move |headers: HeaderMap| async move {
                c1.fetch_add(1, Ordering::SeqCst);
                match who(&headers) {
                    Some("a") => Json(json!({"id": USER_A})).into_response(),
                    Some(_) => Json(json!({"id": USER_B})).into_response(),
                    None => StatusCode::UNAUTHORIZED.into_response(),
                }
            }),
        )
        .route(
            "/rest/v1/profiles",
            get(move |headers: HeaderMap, RawQuery(q): RawQuery| async move {
                c2.fetch_add(1, Ordering::SeqCst);
                let q = q.unwrap_or_default();
                let rows = match who(&headers) {
                    Some("a") if q.contains(USER_A) => json!([{"id": USER_A, "legacy_id": 1, "username": "ana"}]),
                    Some("b") if q.contains(USER_B) => json!([{"id": USER_B, "legacy_id": 2, "username": "bea"}]),
                    _ => json!([]),
                };
                Json(rows)
            }),
        )
        .route(
            "/rest/v1/user_books",
            get(move |headers: HeaderMap, RawQuery(q): RawQuery| async move {
                c3.fetch_add(1, Ordering::SeqCst);
                let q = q.unwrap_or_default();
                assert!(q.contains("order=id.desc"));
                let rows = match who(&headers) {
                    Some("a") if q.contains("legacy_user_id=eq.1") => json!([
                        {"id": 10, "legacy_user_id": 1, "book_id": "x", "status": "reading", "books": {"id": "x", "title": "Libro de Ana"}},
                        {"id": 9, "legacy_user_id": 1, "book_id": "y", "status": "completed", "books": {"id": "y", "title": "Otro"}}
                    ]),
                    // RLS mal configurado a propósito: devuelve también una fila ajena.
                    Some("b") if q.contains("legacy_user_id=eq.2") => json!([
                        {"id": 20, "legacy_user_id": 2, "book_id": "z", "status": "planned", "books": {"id": "z", "title": "Libro de Bea"}},
                        {"id": 10, "legacy_user_id": 1, "book_id": "x", "status": "reading", "books": {"id": "x", "title": "Libro de Ana"}}
                    ]),
                    _ => json!([]),
                };
                Json(rows)
            }),
        )
}

async fn start() -> (Router, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = upstream(calls.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    (librelula_web::app_with_catalog(client), calls, server)
}

async fn call(app: &Router, uri: &str, auth: Option<&str>) -> (StatusCode, HeaderMap, Value) {
    let mut request = Request::builder().uri(uri);
    if let Some(auth) = auth {
        request = request.header("authorization", auth);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn each_person_sees_only_their_own_library() {
    let (app, _, server) = start().await;
    let a = format!("Bearer {TOKEN_A}");
    let b = format!("Bearer {TOKEN_B}");
    // En paralelo, para detectar cualquier mezcla de estado entre peticiones.
    let (ra, rb) = tokio::join!(
        call(&app, "/api/me/library", Some(&a)),
        call(&app, "/api/me/library", Some(&b))
    );
    server.abort();

    let (status, headers, data) = ra;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["vary"], "Authorization");
    assert_eq!(data["profile"]["username"], "ana");
    assert_eq!(data["items"].as_array().unwrap().len(), 2);
    assert_eq!(data["items"][0]["book"]["title"], "Libro de Ana");
    assert!(data["items"][0].get("books").is_none());
    assert_eq!(
        data["counts"],
        json!({"all":2,"reading":1,"rereading":0,"paused":0,"completed":1,"planned":0,"dropped":0})
    );

    let (status, _, data) = rb;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data["profile"]["username"], "bea");
    let items = data["items"].as_array().unwrap();
    assert_eq!(
        items.len(),
        1,
        "una fila ajena nunca llega aunque RLS falle"
    );
    assert!(!data.to_string().contains("Libro de Ana"));
}

#[tokio::test]
async fn me_returns_only_the_session_profile() {
    let (app, _, server) = start().await;
    let (status, _, data) = call(&app, "/api/me", Some(&format!("Bearer {TOKEN_B}"))).await;
    server.abort();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(data["profile"]["id"], USER_B);
}

#[tokio::test]
async fn missing_or_malformed_tokens_never_reach_supabase() {
    let (app, calls, server) = start().await;
    for auth in [
        None,
        Some("Bearer "),
        Some("Basic abc"),
        Some("Bearer a.b"),
        Some("Bearer a.b.c d"),
        Some("Bearer a.b.c.d"),
    ] {
        let (status, _, data) = call(&app, "/api/me/library", auth).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{auth:?}");
        assert!(data["error"].is_string());
    }
    server.abort();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn expired_or_unknown_sessions_are_unauthorized() {
    let (app, _, server) = start().await;
    let (status, _, data) = call(&app, "/api/me/library", Some("Bearer xxx.yyy.zzz")).await;
    server.abort();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(
        !data.to_string().contains("xxx.yyy.zzz"),
        "el token nunca se devuelve"
    );
}

#[tokio::test]
async fn unconfigured_session_routes_fail_closed() {
    for uri in ["/api/me", "/api/me/library"] {
        let (status, _, _) = call(
            &librelula_web::app(),
            uri,
            Some(&format!("Bearer {TOKEN_A}")),
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }
}
