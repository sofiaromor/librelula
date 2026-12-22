//! Post-its, reseñas, propuestas y moderación contra un Supabase simulado.
use axum::{
    Json, Router,
    body::Body,
    extract::RawQuery,
    http::{Method, Request, StatusCode, Uri},
    response::IntoResponse,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const TOKEN: &str = "aaa.bbb.ccc";
const USER: &str = "11111111-1111-4111-8111-111111111111";

/// (método, tabla, filtros ya decodificados, cuerpo).
type Call = (String, String, Vec<(String, String)>, Value);

#[derive(Clone, Copy)]
struct Mock {
    admin: bool,
    broken: bool,
    empty: bool,
}

const READER: Mock = Mock {
    admin: false,
    broken: false,
    empty: false,
};
const ADMIN: Mock = Mock {
    admin: true,
    ..READER
};

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
}

async fn start(mock: Mock) -> Harness {
    let log: Arc<Mutex<Vec<Call>>> = Arc::default();
    let seen = log.clone();
    let upstream = Router::new().fallback(
        move |method: Method, uri: Uri, RawQuery(q): RawQuery, body: String| {
            let seen = seen.clone();
            async move {
                match uri.path() {
                    "/auth/v1/user" => return Json(json!({"id": USER})).into_response(),
                    "/rest/v1/profiles" => {
                        return Json(json!([{"id": USER, "legacy_id": 5, "is_admin": mock.admin}]))
                            .into_response();
                    }
                    _ => {}
                }
                let table = uri.path().replace("/rest/v1/", "");
                let query = reqwest::Url::parse(&format!("http://x/?{}", q.unwrap_or_default()))
                    .unwrap()
                    .query_pairs()
                    .into_owned()
                    .collect();
                let body = serde_json::from_str(&body).unwrap_or(Value::Null);
                seen.lock()
                    .unwrap()
                    .push((method.to_string(), table.clone(), query, body));
                if mock.broken {
                    let error = json!({"code": "42501", "message": "detalle interno"});
                    return (StatusCode::FORBIDDEN, Json(error)).into_response();
                }
                let rows = match table.as_str() {
                    _ if mock.empty => json!([]),
                    "user_books" => json!([
                        {"id": 3, "book_id": "b\"1", "score": 4, "notes": null},
                        {"id": 2, "book_id": "b2", "score": null, "notes": "  "},
                        {"id": 1, "book_id": "b3", "score": 0, "notes": "Bien"},
                    ]),
                    _ => json!([{"id": "b1"}]),
                };
                Json(rows).into_response()
            }
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    Harness {
        app: librelula_web::app_with_catalog(client),
        log,
    }
}

impl Harness {
    async fn send(&self, method: &str, uri: &str, body: Value, auth: bool) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if auth {
            request = request.header("authorization", format!("Bearer {TOKEN}"));
        }
        let request = request.body(Body::from(body.to_string())).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        if status.is_success() {
            assert_eq!(response.headers()["vary"], "Authorization");
        }
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }
    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        self.send(method, uri, body, true).await
    }
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}

fn has(call: &Call, key: &str, value: &str) -> bool {
    call.2.iter().any(|(k, v)| k == key && v == value)
}

const ROUTES: [(&str, &str); 8] = [
    ("GET", "/api/notebook/postits?book_id=b1"),
    ("POST", "/api/notebook/postits"),
    ("DELETE", "/api/notebook/postits/9"),
    ("GET", "/api/notebook/reviews"),
    ("GET", "/api/notebook/proposals"),
    ("GET", "/api/notebook/moderation"),
    ("PUT", "/api/notebook/moderation/b1/approve"),
    ("PUT", "/api/notebook/moderation/b1/reject"),
];

#[tokio::test]
async fn without_session_nothing_reaches_supabase() {
    let h = start(ADMIN).await;
    for (method, uri) in ROUTES {
        let body = json!({"book_id": "b1", "quote": "x"});
        let (status, _) = h.send(method, uri, body, false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn invalid_input_never_reaches_supabase() {
    let h = start(ADMIN).await;
    let long = "a".repeat(1201);
    for (method, uri, body) in [
        ("GET", "/api/notebook/postits", Value::Null),
        ("GET", "/api/notebook/postits?book_id=%20", Value::Null),
        ("POST", "/api/notebook/postits", json!({"quote": "x"})),
        (
            "POST",
            "/api/notebook/postits",
            json!({"book_id": "b1", "quote": " "}),
        ),
        (
            "POST",
            "/api/notebook/postits",
            json!({"book_id": "b1", "quote": long}),
        ),
        ("DELETE", "/api/notebook/postits/x", Value::Null),
        ("DELETE", "/api/notebook/postits/0", Value::Null),
        ("PUT", "/api/notebook/moderation/%0A/approve", Value::Null),
        (
            "PUT",
            "/api/notebook/moderation/b1/reject",
            json!({"note": "a".repeat(2001)}),
        ),
    ] {
        let (status, _) = h.call(method, uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn postits_are_always_limited_to_the_owner() {
    let h = start(READER).await;
    let (status, reply) = h
        .call("GET", "/api/notebook/postits?book_id=b1", Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        reply,
        json!({"authenticated": true, "postits": [{"id": "b1"}]})
    );
    let body = json!({"book_id": " b1 ", "quote": " Frase ", "page": "12", "color": "rojo",
        "legacy_user_id": 99});
    assert_eq!(
        h.call("POST", "/api/notebook/postits", body).await.0,
        StatusCode::OK
    );
    let body = json!({"book_id": "b1", "quote": "x", "page": 1.5, "color": "blue"});
    h.call("POST", "/api/notebook/postits", body).await;
    let (_, deleted) = h
        .call("DELETE", "/api/notebook/postits/9", Value::Null)
        .await;
    assert_eq!(
        deleted,
        json!({"authenticated": true, "deleted": true, "id": 9})
    );

    let calls = h.calls();
    assert!(has(&calls[0], "legacy_user_id", "eq.5") && has(&calls[0], "book_id", "eq.b1"));
    assert!(has(&calls[0], "order", "created_at.asc,id.asc"));
    assert_eq!(
        calls[1].3,
        json!({"legacy_user_id": 5, "book_id": "b1", "quote": "Frase", "page": 12, "color": "yellow"})
    );
    assert_eq!(
        (&calls[2].3["page"], &calls[2].3["color"]),
        (&Value::Null, &json!("blue"))
    );
    assert_eq!(calls[3].0, "DELETE");
    assert!(has(&calls[3], "legacy_user_id", "eq.5") && has(&calls[3], "id", "eq.9"));
}

#[tokio::test]
async fn reviews_fetch_only_books_of_real_reviews_in_one_query() {
    let h = start(READER).await;
    let (status, reply) = h.call("GET", "/api/notebook/reviews", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["rows"].as_array().unwrap().len(), 2);
    assert_eq!(reply["books"], json!([{"id": "b1"}]));
    let calls = h.calls();
    assert_eq!(calls.len(), 2);
    assert!(has(&calls[0], "legacy_user_id", "eq.5"));
    assert!(has(&calls[1], "id", r#"in.("b\"1","b3")"#));
}

#[tokio::test]
async fn proposals_are_filtered_by_the_session_user() {
    let h = start(READER).await;
    let (_, reply) = h.call("GET", "/api/notebook/proposals", Value::Null).await;
    assert_eq!(reply["items"], json!([{"id": "b1"}]));
    let calls = h.calls();
    assert!(has(&calls[0], "created_by", &format!("eq.{USER}")));
    assert!(has(&calls[0], "review_status", "in.(pending,rejected)"));
}

#[tokio::test]
async fn only_an_admin_can_moderate() {
    let h = start(READER).await;
    for (method, uri) in &ROUTES[5..] {
        let (status, _) = h.call(method, uri, json!({})).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn moderation_only_touches_pending_books() {
    let h = start(ADMIN).await;
    for (method, uri) in &ROUTES[5..] {
        let status = h.call(method, uri, json!({"note": " "})).await.0;
        assert_eq!(status, StatusCode::OK, "{method} {uri}");
    }
    let calls = h.calls();
    assert!(
        calls
            .iter()
            .all(|call| has(call, "review_status", "eq.pending"))
    );
    assert!(has(&calls[0], "order", "created_at.desc"));
    assert_eq!(calls[1].0, "PATCH");
    assert!(has(&calls[1], "id", "eq.b1"));
    assert_eq!(calls[1].3["approved_by"], USER);
    assert_eq!(calls[1].3["review_status"], "approved");
    assert_eq!(calls[1].3["rejected_at"], Value::Null);
    assert_eq!(
        calls[2].3["moderation_note"],
        "Propuesta rechazada por moderación."
    );

    let h = start(Mock {
        empty: true,
        ..ADMIN
    })
    .await;
    let (status, reply) = h
        .call("PUT", "/api/notebook/moderation/b1/approve", Value::Null)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(reply["error"], "No se pudo aprobar la propuesta.");
}

#[tokio::test]
async fn supabase_errors_use_our_own_messages() {
    let h = start(Mock {
        broken: true,
        ..ADMIN
    })
    .await;
    let messages = [
        "No se pudieron cargar tus post-its.",
        "No se pudo guardar el post-it.",
        "No se pudo eliminar el post-it.",
        "No se pudieron cargar tus reseñas.",
        "No se pudieron cargar tus propuestas.",
        "No se pudieron cargar las propuestas.",
        "No se pudo aprobar la propuesta.",
        "No se pudo rechazar la propuesta.",
    ];
    for ((method, uri), message) in ROUTES.into_iter().zip(messages) {
        let body = json!({"book_id": "b1", "quote": "x"});
        let (status, reply) = h.call(method, uri, body).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{method} {uri}");
        assert_eq!(reply, json!({"error": message}));
    }
}
