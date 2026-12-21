//! Escrituras de biblioteca: validación, forma de las peticiones y aislamiento.
use axum::{
    Json, Router,
    body::Body,
    extract::RawQuery,
    http::{HeaderMap, Method, Request, StatusCode},
    response::IntoResponse,
    routing::{any, get},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const TOKEN_A: &str = "aaa.bbb.ccc";
const TOKEN_B: &str = "ddd.eee.fff";
const USER_A: &str = "11111111-1111-4111-8111-111111111111";
const USER_B: &str = "22222222-2222-4222-8222-222222222222";

#[derive(Clone, Debug)]
struct Call {
    method: String,
    path: String,
    query: String,
    who: &'static str,
    prefer: String,
    body: Value,
}

fn who(headers: &HeaderMap) -> Option<&'static str> {
    assert_eq!(headers["apikey"], "sb_publishable_test");
    match headers.get("authorization")?.to_str().ok()? {
        v if v == format!("Bearer {TOKEN_A}") => Some("a"),
        v if v == format!("Bearer {TOKEN_B}") => Some("b"),
        _ => None,
    }
}

/// Supabase simulado. `existing` controla si ya hay fila en `user_books`.
fn upstream(log: Arc<Mutex<Vec<Call>>>, existing: bool) -> Router {
    let record = move |path: &'static str| {
        let log = log.clone();
        move |method: Method, headers: HeaderMap, RawQuery(q): RawQuery, body: String| {
            let log = log.clone();
            async move {
                let Some(who) = who(&headers) else {
                    return StatusCode::UNAUTHORIZED.into_response();
                };
                let query = q.unwrap_or_default();
                let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                log.lock().unwrap().push(Call {
                    method: method.to_string(),
                    path: path.into(),
                    query: query.clone(),
                    who,
                    prefer: headers
                        .get("prefer")
                        .map(|v| v.to_str().unwrap().to_owned())
                        .unwrap_or_default(),
                    body: body.clone(),
                });
                let legacy = if who == "a" { 1 } else { 2 };
                let user = if who == "a" { USER_A } else { USER_B };
                match (path, method.as_str()) {
                    ("/auth/v1/user", _) => Json(json!({"id": user})).into_response(),
                    ("/rest/v1/profiles", _) => {
                        Json(json!([{"id": user, "legacy_id": legacy}])).into_response()
                    }
                    ("/rest/v1/books", _) if query.contains("eq.no-existe") => {
                        Json(json!([])).into_response()
                    }
                    ("/rest/v1/books", _) => Json(json!([{"id": "libro-1"}])).into_response(),
                    ("/rest/v1/user_books", "GET") if existing => Json(json!([{
                        "id": 70 + legacy, "status": "reading", "progress": 40,
                        "started_at": "2026-12-01", "read_count": 0}]))
                    .into_response(),
                    ("/rest/v1/user_books", "GET") => Json(json!([])).into_response(),
                    ("/rest/v1/user_books", "PATCH") if !existing => {
                        Json(json!([])).into_response()
                    }
                    ("/rest/v1/user_books", _) => {
                        let mut row = body.as_object().cloned().unwrap_or_default();
                        row.entry("book_id").or_insert(json!("libro-1"));
                        row.entry("status").or_insert(json!("reading"));
                        Json(json!([row])).into_response()
                    }
                    ("/rest/v1/book_reading_metadata", _) => Json(json!([body])).into_response(),
                    _ => StatusCode::NOT_FOUND.into_response(),
                }
            }
        }
    };
    Router::new()
        .route("/auth/v1/user", get(record("/auth/v1/user")))
        .route("/rest/v1/profiles", get(record("/rest/v1/profiles")))
        .route("/rest/v1/books", get(record("/rest/v1/books")))
        .route("/rest/v1/user_books", any(record("/rest/v1/user_books")))
        .route(
            "/rest/v1/book_reading_metadata",
            any(record("/rest/v1/book_reading_metadata")),
        )
}

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
    server: tokio::task::JoinHandle<()>,
}

async fn start(existing: bool) -> Harness {
    let log = Arc::new(Mutex::new(Vec::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = upstream(log.clone(), existing);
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
    async fn put(&self, uri: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method("PUT")
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    fn writes(&self) -> Vec<Call> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.method != "GET")
            .cloned()
            .collect()
    }
}

#[tokio::test]
async fn status_inserts_a_new_row_owned_by_the_session() {
    let h = start(false).await;
    let (status, data) = h
        .put(
            "/api/me/library/libro-1/status",
            Some(TOKEN_B),
            json!({"status": "completed"}),
        )
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["item"]["status"], "completed");
    assert_eq!(data["item"]["progress"], 100);
    let writes = h.writes();
    assert_eq!(writes.len(), 1);
    let w = &writes[0];
    assert_eq!(
        (w.method.as_str(), w.path.as_str(), w.who),
        ("POST", "/rest/v1/user_books", "b")
    );
    assert_eq!(
        w.body["legacy_user_id"], 2,
        "la fila pertenece a quien hace la petición"
    );
    assert_eq!(w.body["book_id"], "libro-1");
    assert_eq!(w.prefer, "return=representation");
}

#[tokio::test]
async fn status_updates_the_existing_row_by_id() {
    let h = start(true).await;
    let (status, data) = h
        .put(
            "/api/me/library/libro-1/status",
            Some(TOKEN_A),
            json!({"status": "paused"}),
        )
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    let writes = h.writes();
    assert_eq!(writes.len(), 1);
    let w = &writes[0];
    assert_eq!((w.method.as_str(), w.who), ("PATCH", "a"));
    assert!(w.query.contains("id=eq.71"), "{}", w.query);
    assert_eq!(w.body["progress"], 40);
    assert_eq!(w.body["started_at"], "2026-12-01");
    assert!(
        w.body.get("legacy_user_id").is_none(),
        "un PATCH nunca cambia la propietaria"
    );
    let reads = h.log.lock().unwrap().clone();
    assert!(reads.iter().any(|c| c.path == "/rest/v1/user_books"
        && c.method == "GET"
        && c.query.contains("legacy_user_id=eq.1")));
}

#[tokio::test]
async fn progress_upserts_and_saves_chapter_metadata() {
    let h = start(true).await;
    let body = json!({"progress_mode": "chapters", "total_chapters": 10, "current_chapter": 3});
    let (status, data) = h
        .put("/api/me/library/libro-1/progress", Some(TOKEN_A), body)
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["item"]["progress"], 30);
    let writes = h.writes();
    assert_eq!(writes.len(), 2);
    assert!(
        writes[0]
            .query
            .contains("on_conflict=legacy_user_id%2Cbook_id")
            || writes[0]
                .query
                .contains("on_conflict=legacy_user_id,book_id")
    );
    assert_eq!(
        writes[0].prefer,
        "resolution=merge-duplicates,return=representation"
    );
    assert_eq!(writes[0].body["legacy_user_id"], 1);
    assert_eq!(writes[0].body["status"], "reading");
    assert_eq!(writes[1].path, "/rest/v1/book_reading_metadata");
    assert_eq!(writes[1].body["total_chapters"], 10);
    assert_eq!(writes[1].body["updated_by"], USER_A);
}

#[tokio::test]
async fn score_only_updates_the_session_row() {
    let h = start(true).await;
    let (status, data) = h
        .put(
            "/api/me/library/libro-1/score",
            Some(TOKEN_B),
            json!({"score": 4}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{data}");
    let w = &h.writes()[0];
    assert_eq!((w.method.as_str(), w.who), ("PATCH", "b"));
    assert!(w.query.contains("legacy_user_id=eq.2") && w.query.contains("book_id=eq.libro-1"));
    assert_eq!(w.body, json!({"score": 4.0}));
    h.server.abort();

    let h = start(false).await;
    let (status, _) = h
        .put(
            "/api/me/library/libro-1/score",
            Some(TOKEN_A),
            json!({"score": 5}),
        )
        .await;
    h.server.abort();
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "no se puntúa un libro que no está en tu biblioteca"
    );
}

#[tokio::test]
async fn invalid_requests_never_write() {
    let h = start(true).await;
    let cases = [
        (
            "/api/me/library/libro-1/status",
            Some(TOKEN_A),
            json!({"status": "remove"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/me/library/libro-1/status",
            Some(TOKEN_A),
            json!({"status": "otro"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/me/library/no-existe/status",
            Some(TOKEN_A),
            json!({"status": "reading"}),
            StatusCode::NOT_FOUND,
        ),
        (
            "/api/me/library/libro-1/score",
            Some(TOKEN_A),
            json!({"score": 0}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/me/library/libro-1/score",
            Some(TOKEN_A),
            json!({"score": 6}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/me/library/libro-1/score",
            Some(TOKEN_A),
            json!({"score": "x"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/me/library/libro-1/progress",
            Some(TOKEN_A),
            json!([1, 2]),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/me/library/libro-1/progress",
            None,
            json!({"progress": 50}),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "/api/me/library/libro-1/status",
            Some("malo"),
            json!({"status": "reading"}),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "/api/me/library/libro-1/score",
            Some("xxx.yyy.zzz"),
            json!({"score": 3}),
            StatusCode::UNAUTHORIZED,
        ),
    ];
    for (uri, token, body, expected) in cases {
        let (status, data) = h.put(uri, token, body.clone()).await;
        assert_eq!(status, expected, "{uri} {body}");
        assert!(data["error"].is_string(), "{uri} {body}");
    }
    h.server.abort();
    assert!(h.writes().is_empty());
}

#[tokio::test]
async fn unconfigured_writes_fail_closed() {
    for field in ["status", "progress", "score"] {
        let response = librelula_web::app()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/me/library/libro-1/{field}"))
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {TOKEN_A}"))
                    .body(Body::from(r#"{"status":"reading","score":3}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
