//! Lectura de reseñas: visitante frente a sesión, y privacidad de la consulta.
use axum::{
    Json, Router,
    body::Body,
    extract::{OriginalUri, RawQuery},
    http::{HeaderMap, Request, StatusCode},
    response::IntoResponse,
    routing::any,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const TOKEN_A: &str = "aaa.bbb.ccc";
const USER_A: &str = "11111111-1111-4111-8111-111111111111";

#[derive(Clone, Debug)]
struct Call {
    path: String,
    query: String,
    auth: Option<String>,
}

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
    server: tokio::task::JoinHandle<()>,
}

/// `profiles_fail` simula que los perfiles no se pueden leer.
async fn start(profiles_fail: bool) -> Harness {
    let log = Arc::new(Mutex::new(Vec::<Call>::new()));
    let record = log.clone();
    let handler = move |OriginalUri(uri): OriginalUri,
                        headers: HeaderMap,
                        RawQuery(q): RawQuery| {
        let log = record.clone();
        async move {
            assert_eq!(headers["apikey"], "sb_publishable_test");
            let auth = headers
                .get("authorization")
                .map(|v| v.to_str().unwrap().to_owned());
            let path = uri.path().to_owned();
            let query = q.unwrap_or_default();
            log.lock().unwrap().push(Call {
                path: path.clone(),
                query: query.clone(),
                auth: auth.clone(),
            });
            if auth.is_some() && auth.as_deref() != Some(&format!("Bearer {TOKEN_A}")) {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            match path.as_str() {
                "/auth/v1/user" => Json(json!({"id": USER_A})).into_response(),
                "/rest/v1/profiles" if query.contains("select=id%2Clegacy_id%2Cusername") || query.contains("username") => {
                    Json(json!([{"id": USER_A, "legacy_id": 7, "username": "ana"}])).into_response()
                }
                "/rest/v1/profiles" if profiles_fail => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                "/rest/v1/profiles" => Json(json!([{"id": USER_A, "legacy_id": 7}])).into_response(),
                "/rest/v1/books" if query.contains("eq.no-existe") => Json(json!([])).into_response(),
                "/rest/v1/books" => Json(json!([{"id": "libro-1"}])).into_response(),
                "/rest/v1/user_books" => Json(json!([
                    {"id": 1, "legacy_user_id": 7, "score": 5, "notes": "Mía", "finished_at": "2026-01-01"},
                    {"id": 2, "legacy_user_id": 8, "score": 3, "notes": "Otra", "finished_at": "2026-05-01"}
                ])).into_response(),
                "/rest/v1/review_vibes" => Json(json!([{"legacy_user_id": 7, "vibe": "cozy"}])).into_response(),
                "/rest/v1/review_atmosphere" => Json(json!([])).into_response(),
                "/rest/v1/legacy_users" => Json(json!([{"legacy_id": 7, "username": "ana"}, {"legacy_id": 8, "username": "bea"}])).into_response(),
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new().fallback(any(handler));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    Harness {
        app: librelula_web::app_with_catalog(client),
        log,
        server,
    }
}

impl Harness {
    async fn get(&self, uri: &str, auth: Option<&str>) -> (StatusCode, HeaderMap, Value) {
        let mut request = Request::builder().uri(uri);
        if let Some(auth) = auth {
            request = request.header("authorization", auth);
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            headers,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    fn calls(&self) -> Vec<Call> {
        self.log.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn visitors_read_without_any_token() {
    let h = start(false).await;
    let (status, headers, data) = h.get("/api/books/libro-1/reviews", None).await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(data["authenticated"], false);
    assert_eq!(data["my_review"], Value::Null);
    assert_eq!(data["reviews"].as_array().unwrap().len(), 2);
    assert!(
        data["reviews"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["is_mine"] == false)
    );
    let calls = h.calls();
    assert!(
        calls.iter().all(|c| c.auth.is_none()),
        "un visitante nunca envía token"
    );
    assert!(!calls.iter().any(|c| c.path == "/auth/v1/user"));
    let users = calls
        .iter()
        .find(|c| c.path == "/rest/v1/legacy_users")
        .unwrap();
    assert!(
        users.query.contains("in.%287%2C8%29") || users.query.contains("in.(7,8)"),
        "{}",
        users.query
    );
    for table in ["user_books", "review_vibes", "review_atmosphere"] {
        let call = calls
            .iter()
            .find(|c| c.path == format!("/rest/v1/{table}"))
            .unwrap();
        assert!(call.query.contains("book_id=eq.libro-1"), "{table}");
    }
}

#[tokio::test]
async fn a_session_marks_its_own_review_first() {
    let h = start(false).await;
    let (status, _, data) = h
        .get(
            "/api/books/libro-1/reviews",
            Some(&format!("Bearer {TOKEN_A}")),
        )
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["authenticated"], true);
    assert_eq!(data["reviews"][0]["is_mine"], true);
    assert_eq!(data["reviews"][0]["profile_id"], USER_A);
    assert_eq!(data["my_review"]["review"], "Mía");
    assert_eq!(data["my_review"]["vibes"], json!(["cozy"]));
    assert!(
        h.calls()
            .iter()
            .all(|c| c.auth.as_deref() == Some(&format!("Bearer {TOKEN_A}")))
    );
}

#[tokio::test]
async fn unreadable_profiles_leave_reviews_without_links() {
    let h = start(true).await;
    let (status, _, data) = h.get("/api/books/libro-1/reviews", None).await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert!(
        data["reviews"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["profile_id"].is_null())
    );
}

#[tokio::test]
async fn bad_tokens_and_missing_books_fail_without_leaking() {
    let h = start(false).await;
    for auth in ["Bearer ", "Basic abc", "Bearer a.b"] {
        let (status, _, _) = h.get("/api/books/libro-1/reviews", Some(auth)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{auth}");
    }
    assert!(
        h.calls().is_empty(),
        "un token mal formado no llega a Supabase"
    );
    let (status, _, _) = h
        .get("/api/books/libro-1/reviews", Some("Bearer xxx.yyy.zzz"))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, data) = h.get("/api/books/no-existe/reviews", None).await;
    h.server.abort();
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(data["error"], "El libro no existe.");
}

#[tokio::test]
async fn unconfigured_reviews_fail_closed() {
    let response = librelula_web::app()
        .oneshot(
            Request::builder()
                .uri("/api/books/libro-1/reviews")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
