//! Quitar libros y reseñas: forma de las peticiones, reglas y aislamiento.
use axum::{
    Json, Router,
    body::Body,
    extract::{OriginalUri, RawQuery},
    http::{HeaderMap, Method, Request, StatusCode},
    response::IntoResponse,
    routing::any,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const TOKEN_A: &str = "aaa.bbb.ccc";
const TOKEN_B: &str = "ddd.eee.fff";

#[derive(Clone, Debug)]
struct Call {
    method: String,
    path: String,
    query: String,
    who: &'static str,
    prefer: String,
    body: Value,
}

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
    server: tokio::task::JoinHandle<()>,
}

/// Supabase simulado; `finished` decide si la lectura está terminada.
async fn start(finished: bool) -> Harness {
    let log = Arc::new(Mutex::new(Vec::<Call>::new()));
    let record = log.clone();
    let handler = move |method: Method,
                        OriginalUri(uri): OriginalUri,
                        headers: HeaderMap,
                        RawQuery(q): RawQuery,
                        body: String| {
        let log = record.clone();
        async move {
            assert_eq!(headers["apikey"], "sb_publishable_test");
            let who = match headers.get("authorization").and_then(|v| v.to_str().ok()) {
                Some(v) if v == format!("Bearer {TOKEN_A}") => "a",
                Some(v) if v == format!("Bearer {TOKEN_B}") => "b",
                _ => return StatusCode::UNAUTHORIZED.into_response(),
            };
            let path = uri.path().to_owned();
            let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            log.lock().unwrap().push(Call {
                method: method.to_string(),
                path: path.clone(),
                query: q.unwrap_or_default(),
                who,
                prefer: headers
                    .get("prefer")
                    .map(|v| v.to_str().unwrap().to_owned())
                    .unwrap_or_default(),
                body: body.clone(),
            });
            let (legacy, user) = if who == "a" {
                (1, "11111111-1111-4111-8111-111111111111")
            } else {
                (2, "22222222-2222-4222-8222-222222222222")
            };
            match (path.as_str(), method.as_str()) {
                ("/auth/v1/user", _) => Json(json!({"id": user})).into_response(),
                ("/rest/v1/profiles", _) => {
                    Json(json!([{"id": user, "legacy_id": legacy}])).into_response()
                }
                ("/rest/v1/user_books", "GET") if finished => Json(
                    json!([{"status": "completed", "progress": 100, "finished_at": "2026-12-01"}]),
                )
                .into_response(),
                ("/rest/v1/user_books", "GET") => {
                    Json(json!([{"status": "reading", "progress": 40, "finished_at": null}]))
                        .into_response()
                }
                (_, "GET") => Json(json!([])).into_response(),
                _ => Json(json!([body])).into_response(),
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
    async fn send(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let body = match body {
            Some(body) => {
                request = request.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = self
            .app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    /// Llamadas a tablas (sin la comprobación de sesión).
    fn table_calls(&self) -> Vec<Call> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.path != "/auth/v1/user" && c.path != "/rest/v1/profiles")
            .cloned()
            .collect()
    }
    fn writes(&self) -> Vec<Call> {
        self.table_calls()
            .into_iter()
            .filter(|c| c.method != "GET")
            .collect()
    }
}

fn owns(call: &Call, legacy: i64) -> bool {
    call.query.contains(&format!("legacy_user_id=eq.{legacy}"))
        && call.query.contains("book_id=eq.libro-1")
}

#[tokio::test]
async fn removing_a_book_only_deletes_the_session_row() {
    let h = start(true).await;
    let (status, data) = h
        .send("DELETE", "/api/me/library/libro-1", Some(TOKEN_B), None)
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data, json!({"ok": true, "book_id": "libro-1"}));
    let writes = h.writes();
    assert_eq!(writes.len(), 1);
    assert_eq!(
        (
            writes[0].method.as_str(),
            writes[0].path.as_str(),
            writes[0].who
        ),
        ("DELETE", "/rest/v1/user_books", "b")
    );
    assert!(owns(&writes[0], 2), "{}", writes[0].query);
}

#[tokio::test]
async fn a_full_review_saves_text_vibes_and_atmosphere_for_the_session() {
    let h = start(true).await;
    let body = json!({"score": 5, "review": "  Precioso  ", "vibes": ["cozy", "cozy", "inventada", "dark"],
        "atmosphere": {"pace": 80, "tension": 140}});
    let (status, data) = h
        .send("PUT", "/api/me/reviews/libro-1", Some(TOKEN_A), Some(body))
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["message"], "Tu reseña se ha guardado correctamente.");

    let calls = h.table_calls();
    let steps: Vec<(&str, &str)> = calls
        .iter()
        .map(|c| (c.method.as_str(), c.path.as_str()))
        .collect();
    assert_eq!(
        steps,
        [
            ("GET", "/rest/v1/user_books"),
            ("POST", "/rest/v1/user_books"),
            ("DELETE", "/rest/v1/review_vibes"),
            ("POST", "/rest/v1/review_vibes"),
            ("POST", "/rest/v1/review_atmosphere"),
        ]
    );
    assert!(calls.iter().all(|c| c.who == "a"));
    assert!(owns(&calls[0], 1) && owns(&calls[2], 1));
    assert_eq!(
        calls[1].body,
        json!({"legacy_user_id": 1, "book_id": "libro-1", "score": 5, "notes": "Precioso"})
    );
    assert_eq!(
        calls[1].prefer,
        "resolution=merge-duplicates,return=representation"
    );
    assert_eq!(
        calls[3].body,
        json!([
            {"legacy_user_id": 1, "book_id": "libro-1", "vibe": "cozy"},
            {"legacy_user_id": 1, "book_id": "libro-1", "vibe": "dark"}
        ])
    );
    let atmosphere = &calls[4].body;
    assert_eq!(
        (
            atmosphere["pace"].clone(),
            atmosphere["tension"].clone(),
            atmosphere["warmth"].clone()
        ),
        (json!(80), json!(100), json!(50))
    );
    assert_eq!(atmosphere["legacy_user_id"], 1);
    assert!(atmosphere["updated_at"].as_str().unwrap().ends_with('Z'));
}

#[tokio::test]
async fn reviews_require_a_finished_reading() {
    let h = start(false).await;
    let (status, data) = h
        .send(
            "PUT",
            "/api/me/reviews/libro-1",
            Some(TOKEN_A),
            Some(json!({"score": 4, "review": "Hola"})),
        )
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        data["error"],
        "Podrás escribir una reseña cuando termines el libro."
    );
    assert!(h.writes().is_empty());
}

#[tokio::test]
async fn rating_only_skips_the_reading_check_and_keeps_notes() {
    let h = start(false).await;
    let (status, data) = h
        .send(
            "PUT",
            "/api/me/reviews/libro-1",
            Some(TOKEN_B),
            Some(json!({"score": "3", "rating_only": true, "review": "ignorada"})),
        )
        .await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["message"], "Tu puntuación se ha guardado.");
    let calls = h.table_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].body,
        json!({"legacy_user_id": 2, "book_id": "libro-1", "score": 3}),
        "no toca la reseña"
    );
}

#[tokio::test]
async fn deleting_parts_of_a_review_follows_the_target() {
    let h = start(true).await;
    let (status, data) = h
        .send(
            "DELETE",
            "/api/me/reviews/libro-1?target=rating",
            Some(TOKEN_A),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["message"], "Tu puntuación se ha borrado.");
    let writes = h.writes();
    assert_eq!(writes.len(), 1);
    assert_eq!(
        (writes[0].method.as_str(), writes[0].body.clone()),
        ("PATCH", json!({"score": null}))
    );
    assert!(owns(&writes[0], 1));
    h.log.lock().unwrap().clear();

    let (status, _) = h
        .send("DELETE", "/api/me/reviews/libro-1", Some(TOKEN_A), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let writes = h.writes();
    let steps: Vec<(&str, &str)> = writes
        .iter()
        .map(|c| (c.method.as_str(), c.path.as_str()))
        .collect();
    assert_eq!(
        steps,
        [
            ("DELETE", "/rest/v1/review_vibes"),
            ("DELETE", "/rest/v1/review_atmosphere"),
            ("PATCH", "/rest/v1/user_books"),
        ]
    );
    assert!(writes.iter().all(|c| owns(c, 1)));
    assert_eq!(writes[2].body, json!({"score": null, "notes": null}));
    h.server.abort();
}

#[tokio::test]
async fn invalid_review_requests_never_write() {
    let h = start(true).await;
    let cases = [
        (
            "PUT",
            "/api/me/reviews/libro-1",
            Some(TOKEN_A),
            Some(json!({"score": 7})),
            StatusCode::BAD_REQUEST,
        ),
        (
            "PUT",
            "/api/me/reviews/libro-1",
            Some(TOKEN_A),
            Some(json!({"score": 2.5})),
            StatusCode::BAD_REQUEST,
        ),
        (
            "PUT",
            "/api/me/reviews/libro-1",
            Some(TOKEN_A),
            Some(json!("texto")),
            StatusCode::BAD_REQUEST,
        ),
        (
            "DELETE",
            "/api/me/reviews/libro-1?target=todo",
            Some(TOKEN_A),
            None,
            StatusCode::BAD_REQUEST,
        ),
        (
            "PUT",
            "/api/me/reviews/libro-1",
            None,
            Some(json!({"score": 4})),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "DELETE",
            "/api/me/library/libro-1",
            None,
            None,
            StatusCode::UNAUTHORIZED,
        ),
        (
            "DELETE",
            "/api/me/reviews/libro-1",
            Some("xxx.yyy.zzz"),
            None,
            StatusCode::UNAUTHORIZED,
        ),
    ];
    for (method, uri, token, body, expected) in cases {
        let (status, data) = h.send(method, uri, token, body.clone()).await;
        assert_eq!(status, expected, "{method} {uri} {body:?}");
        assert!(data["error"].is_string(), "{method} {uri}");
    }
    h.server.abort();
    assert!(h.writes().is_empty());
}
