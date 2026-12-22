//! Actividad de Inicio, lector y lomos, con Supabase simulado.
use axum::{
    Json, Router,
    body::Body,
    extract::RawQuery,
    http::{HeaderMap, Method, Request, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const TOKEN: &str = "aaa.bbb.ccc";
const USER: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
const ID: &str = "33333333-3333-4333-8333-333333333333";

/// (método, tabla o rpc, consulta descodificada, cuerpo, prefer)
type Call = (String, String, String, Value, String);

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
}

fn decode(query: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = query.bytes();
    while let Some(b) = rest.next() {
        match b {
            b'%' => {
                let hex = [rest.next().unwrap(), rest.next().unwrap()];
                bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap());
            }
            b'+' => bytes.push(b' '),
            b => bytes.push(b),
        }
    }
    String::from_utf8(bytes).unwrap()
}

/// `answer` decide todo lo que no sea la sesión y el perfil.
async fn start(answer: fn(&str, &str, &Value) -> Response) -> Harness {
    let log: Arc<Mutex<Vec<Call>>> = Arc::default();
    let seen = log.clone();
    let upstream = Router::new().fallback(
        move |method: Method, uri: Uri, RawQuery(q): RawQuery, headers: HeaderMap, body: String| {
            let seen = seen.clone();
            async move {
                assert_eq!(headers["apikey"], "sb_publishable_test");
                match uri.path() {
                    "/auth/v1/user" => return Json(json!({"id": USER})).into_response(),
                    "/rest/v1/profiles" => {
                        return Json(json!([{"id": USER, "legacy_id": 7}])).into_response();
                    }
                    _ => {}
                }
                let body = serde_json::from_str(&body).unwrap_or(Value::Null);
                let path = uri.path().replace("/rest/v1/", "");
                let reply = answer(method.as_str(), &path, &body);
                let prefer = headers
                    .get("prefer")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_owned();
                seen.lock().unwrap().push((
                    method.to_string(),
                    path,
                    decode(&q.unwrap_or_default()),
                    body,
                    prefer,
                ));
                reply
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
    async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        self.send(method, uri, body, true).await
    }
    async fn send(&self, method: &str, uri: &str, body: Value, auth: bool) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/me/reader/{uri}"))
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
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}

fn row(_: &str, _: &str, _: &Value) -> Response {
    Json(json!([{"id": ID, "page_goal": 90}])).into_response()
}

fn empty(_: &str, _: &str, _: &Value) -> Response {
    Json(json!([])).into_response()
}

fn broken(_: &str, _: &str, _: &Value) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"code": "23514", "message": "secreto interno", "details": "detalle interno"})),
    )
        .into_response()
}

#[tokio::test]
async fn private_routes_need_a_session() {
    let api = start(row).await;
    for (method, uri) in [
        ("PUT", "weekly-goal"),
        ("POST", "progress-log"),
        ("POST", "posts"),
        ("GET", "thread?book_id=b"),
        ("POST", "likes"),
        ("POST", "comments"),
        ("GET", "documents?book_id=b"),
        ("POST", "documents"),
        ("DELETE", &format!("documents/{ID}")),
        ("GET", "state?book_id=b"),
        ("PUT", "progress"),
        ("POST", "annotations"),
        ("DELETE", &format!("annotations/{ID}")),
        ("PUT", &format!("annotations/{ID}/share")),
        ("GET", "spines"),
        ("PUT", "spines"),
        ("PATCH", "spines"),
        ("DELETE", "spines?book_id=b"),
    ] {
        let (status, _) = api.send(method, uri, json!({}), false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert!(api.calls().is_empty());
}

#[tokio::test]
async fn invalid_input_never_reaches_supabase() {
    let api = start(row).await;
    let long = "x".repeat(1201);
    for (method, uri, body) in [
        ("PUT", "weekly-goal", json!({"page_goal": 0})),
        ("POST", "progress-log", json!({"book_id": ""})),
        ("GET", "thread?book_id=b&profile_id=1)", json!({})),
        ("POST", "likes", json!({"activity_key": "post:1&or=(x)"})),
        (
            "POST",
            "comments",
            json!({"activity_key": "review:1", "body": " "}),
        ),
        (
            "POST",
            "comments",
            json!({"activity_key": "review:1", "body": long}),
        ),
        ("POST", "posts", json!({"body": ""})),
        ("DELETE", "documents/eq.1", json!({})),
        ("DELETE", "annotations/not-an-id", json!({})),
        ("DELETE", "spines", json!({})),
        ("DELETE", "spines?book_id=", json!({})),
        ("PATCH", "spines", json!({"crop_x": 1})),
        ("PUT", "progress", json!({"book_id": "b", "progress": 101})),
        (
            "PUT",
            "progress",
            json!({"book_id": "b", "progress": 1, "document_id": "1"}),
        ),
        ("POST", "annotations", json!({"book_id": "b"})),
        (
            "POST",
            "documents",
            json!({"book_id": "b", "format": "exe"}),
        ),
    ] {
        let (status, _) = api.call(method, uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    assert!(api.calls().is_empty());
}

#[tokio::test]
async fn paths_from_other_people_are_rejected_before_writing() {
    let api = start(row).await;
    for (uri, body) in [
        (
            "posts",
            json!({"body": "a", "image_path": format!("{OTHER}/{ID}.jpg")}),
        ),
        (
            "posts",
            json!({"body": "a", "image_path": format!("{USER}/../{OTHER}/{ID}.jpg")}),
        ),
        (
            "documents",
            json!({"book_id": "b", "format": "pdf", "original_name": "a.pdf", "size_bytes": 1,
                "storage_path": format!("{OTHER}/b/{ID}.pdf")}),
        ),
        (
            "documents",
            json!({"book_id": "b", "format": "pdf", "original_name": "a.pdf", "size_bytes": 1,
                "storage_path": format!("{USER}/otro/{ID}.pdf")}),
        ),
    ] {
        let (status, _) = api.call("POST", uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
    }
    let spine = json!({"book_id": "b", "storage_path": format!("{OTHER}/b/spine-1.jpg")});
    assert_eq!(
        api.call("PUT", "spines", spine).await.0,
        StatusCode::BAD_REQUEST
    );
    assert!(api.calls().is_empty());
}

#[tokio::test]
async fn own_uploads_are_saved_as_the_session_owner() {
    let api = start(row).await;
    let body = json!({"owner_id": OTHER, "book_id": "libro 1", "format": "epub",
        "original_name": "a.epub", "size_bytes": 10,
        "storage_path": format!("{USER}/libro-1/{ID}.epub")});
    assert_eq!(api.call("POST", "documents", body).await.0, StatusCode::OK);
    let spine =
        json!({"book_id": "b", "storage_path": format!("{USER}/b/spine-12.png"), "crop_zoom": 9});
    assert_eq!(api.call("PUT", "spines", spine).await.0, StatusCode::OK);
    let post = json!({"author_id": OTHER, "body": "", "image_path": format!("{USER}/1700-a1.jpg")});
    let (_, saved) = api.call("POST", "posts", post).await;
    assert_eq!(saved["item"]["id"], ID);
    let calls = api.calls();
    assert_eq!(calls[0].3["owner_id"], USER);
    assert_eq!(calls[0].3["mime_type"], "application/epub+zip");
    assert!(calls[0].2.contains("on_conflict=owner_id,book_id,format"));
    assert!(calls[0].4.contains("merge-duplicates"));
    assert_eq!(calls[1].3["user_id"], USER);
    assert_eq!(calls[1].3["crop_zoom"], 3);
    assert_eq!(calls[2].3["author_id"], USER);
    assert_eq!(calls[2].3["body"], "Compartió una imagen.");
}

#[tokio::test]
async fn like_is_added_when_missing_and_removed_when_present() {
    let body = json!({"activity_key": "status:4:reading:2026-12-01"});
    let api = start(|method, _, _| match method {
        "GET" => Json(json!([])).into_response(),
        _ => Json(json!([{}])).into_response(),
    })
    .await;
    let (_, reply) = api.call("POST", "likes", body.clone()).await;
    assert_eq!(reply["liked"], true);
    let calls = api.calls();
    assert_eq!(calls[1].0, "POST");
    assert_eq!(calls[1].3["user_id"], USER);

    let api = start(row).await;
    let (_, reply) = api.call("POST", "likes", body).await;
    assert_eq!(reply["liked"], false);
    let calls = api.calls();
    assert_eq!(calls[1].0, "DELETE");
    assert!(calls[1].2.contains(&format!("user_id=eq.{USER}")));
    assert!(
        calls[1]
            .2
            .contains("activity_key=eq.status:4:reading:2026-12-01")
    );
}

#[tokio::test]
async fn private_reads_and_deletes_are_filtered_by_owner() {
    let api = start(empty).await;
    let (_, state) = api.call("GET", "state?book_id=b", json!({})).await;
    assert_eq!(
        state,
        json!({"ok": true, "progress": null, "annotations": []})
    );
    for uri in ["documents?book_id=b", "spines", "spines?book_id=b"] {
        assert_eq!(api.call("GET", uri, json!({})).await.0, StatusCode::OK);
    }
    for uri in [
        format!("annotations/{ID}"),
        format!("documents/{ID}"),
        "spines?book_id=b".into(),
    ] {
        assert_eq!(api.call("DELETE", &uri, json!({})).await.0, StatusCode::OK);
    }
    let calls = api.calls();
    assert_eq!(calls.len(), 8);
    for (method, table, query, ..) in &calls {
        let owner = if table == "user_book_spines" {
            "user_id"
        } else {
            "owner_id"
        };
        assert!(
            query.contains(&format!("{owner}=eq.{USER}")),
            "{method} {table} {query}"
        );
    }
    // Recortar un lomo que no es propio no encuentra ninguna fila.
    let (status, _) = api.call("PATCH", "spines", json!({"book_id": "b"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn progress_is_saved_with_a_single_write() {
    let api = start(row).await;
    let body = json!({"book_id": "b", "document_id": null, "progress": 40,
        "locator": {"page": 3}, "current_page": 3, "current_chapter": null});
    let (status, reply) = api.call("PUT", "progress", body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["item"]["id"], ID);
    let calls = api.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].1, "reader_book_progress");
    assert!(calls[0].2.contains("on_conflict=owner_id,book_id"));
    assert_eq!(calls[0].3["owner_id"], USER);
}

#[tokio::test]
async fn reading_log_counts_pages_and_tolerates_failures() {
    let api = start(row).await;
    let body = json!({"book_id": "b", "previous_progress": 10, "new_progress": 25,
        "total_pages": 333, "note": "", "spoiler": false});
    let (_, reply) = api.call("POST", "progress-log", body.clone()).await;
    assert_eq!(reply["entry"]["id"], ID);
    let calls = api.calls();
    assert_eq!(calls[0].3["pages_delta"], 50);
    assert_eq!(calls[0].3["legacy_user_id"], 7);

    let api = start(broken).await;
    let (status, reply) = api.call("POST", "progress-log", body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["entry"], Value::Null);
}

#[tokio::test]
async fn errors_use_our_own_messages() {
    let api = start(broken).await;
    for (method, uri, body, message) in [
        (
            "PUT",
            "weekly-goal",
            json!({"page_goal": 9}),
            "No se pudo guardar tu meta semanal.",
        ),
        (
            "POST",
            "likes",
            json!({"activity_key": "review:1"}),
            "No se pudo actualizar el me gusta.",
        ),
        (
            "GET",
            "state?book_id=b",
            json!({}),
            "No se pudo acceder al lector.",
        ),
        (
            "GET",
            "club-books?search=x",
            json!({}),
            "No se pudieron buscar libros del catálogo.",
        ),
    ] {
        let (status, reply) = api.call(method, uri, body).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{uri}");
        assert_eq!(reply, json!({"error": message}));
    }

    let api = start(|_, _, _| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"code": "PGRST205", "message": "x"})),
        )
            .into_response()
    })
    .await;
    let (status, reply) = api.call("GET", "documents?book_id=b", json!({})).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        reply["error"]
            .as_str()
            .unwrap()
            .contains("reader-documents-v1.sql")
    );
}

#[tokio::test]
async fn thread_falls_back_only_for_the_own_history() {
    let api = start(|_, path, _| match path {
        "rpc/reader_book_thread" => (StatusCode::NOT_FOUND, Json(json!({}))).into_response(),
        _ => Json(json!([{"id": 1}])).into_response(),
    })
    .await;
    let (_, reply) = api.call("GET", "thread?book_id=b", json!({})).await;
    assert_eq!(reply["legacy_rows"], json!([{"id": 1}]));
    assert!(api.calls()[1].2.contains("legacy_user_id=eq.7"));
    let uri = format!("thread?book_id=b&profile_id={OTHER}");
    let (status, reply) = api.call("GET", &uri, json!({})).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(reply["error"].as_str().unwrap().contains("V9"));
    assert_eq!(api.calls().len(), 1);
}

#[tokio::test]
async fn book_searches_cannot_inject_filters() {
    let api = start(|_, path, _| match path {
        "books" => Json(json!([])).into_response(),
        _ => Json(json!({"books": [{"id": "b"}], "total": 1})).into_response(),
    })
    .await;
    let uri = "club-books?search=a%22%2Creview_status.neq.x%29";
    assert_eq!(api.call("GET", uri, json!({})).await.0, StatusCode::OK);
    let (_, reply) = api
        .call("GET", "post-books?search=a%2Cb%29", json!({}))
        .await;
    assert_eq!(reply["books"], json!([{"id": "b"}]));
    let (_, reply) = api.call("GET", "post-books?search=a", json!({})).await;
    assert_eq!(reply["books"], json!([]));
    let calls = api.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls[0].2.contains("review_status=eq.approved"));
    assert!(calls[0].2.contains("limit=12"));
    assert!(
        calls[0]
            .2
            .contains(r#"or=(title.ilike."%a\" review_status.neq.x %",author.ilike."#)
    );
    assert_eq!(calls[1].3["p_search"], "a,b)");
    assert_eq!(calls[1].3["p_page_size"], 8);
}
