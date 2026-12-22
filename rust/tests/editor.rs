//! Alta, edición y borrado de libros: moderación, deshacer y permisos.
use axum::{
    Json, Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const TOKEN: &str = "aaa.bbb.ccc";
const USER: &str = "11111111-1111-4111-8111-111111111111";
const EDITION: &str = "33333333-3333-4333-8333-333333333333";

#[derive(Debug)]
struct Call {
    method: String,
    path: String,
    query: String,
    body: Value,
    prefer: String,
}

/// Respuesta propia de la prueba; `None` deja la respuesta por defecto.
type Answer = fn(&str, &str, &str) -> Option<Response>;

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
}

fn broken(code: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"code": code, "message": "secreto interno book_editions", "details": "x"})),
    )
        .into_response()
}

fn list(value: Value) -> Response {
    Json(value).into_response()
}

async fn start(admin: bool, answer: Answer) -> Harness {
    let log: Arc<Mutex<Vec<Call>>> = Arc::default();
    let seen = log.clone();
    let upstream = Router::new().fallback(
        move |method: Method, uri: Uri, headers: HeaderMap, body: String| {
            let seen = seen.clone();
            async move {
                assert_eq!(headers["apikey"], "sb_publishable_test");
                match uri.path() {
                    "/auth/v1/user" => return list(json!({"id": USER})),
                    "/rest/v1/profiles" => {
                        return list(json!([{"id": USER, "legacy_id": 7, "is_admin": admin}]));
                    }
                    _ => {}
                }
                let path = uri.path().replace("/rest/v1/", "");
                let query = uri.query().unwrap_or_default().replace("%2C", ",");
                seen.lock().unwrap().push(Call {
                    method: method.to_string(),
                    path: path.clone(),
                    query: query.clone(),
                    body: serde_json::from_str(&body).unwrap_or(Value::Null),
                    prefer: headers
                        .get("prefer")
                        .map(|value| value.to_str().unwrap().to_owned())
                        .unwrap_or_default(),
                });
                answer(method.as_str(), &path, &query).unwrap_or_else(|| {
                    list(match path.as_str() {
                        "books" => json!([{"id": "b1", "title": "Obra", "publisher": "Sello",
                            "year": 2020, "isbn": "978-1", "language": "es"}]),
                        "book_editions" => json!([{"id": EDITION, "title": "Obra"}]),
                        _ => json!([{"edition_id": EDITION}]),
                    })
                })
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

fn summary(calls: &[Call]) -> Vec<String> {
    calls
        .iter()
        .map(|call| format!("{} {}", call.method, call.path))
        .collect()
}

fn visual() -> Value {
    json!({"product_image_url": "https://img.example/a.jpg", "image_gallery": [],
        "front_quad": [[0, 0], [1, 0], [1, 1], [0, 1]], "fore_edge_quad": null})
}

fn new_book() -> Value {
    json!({
        "book": {"id": "b1", "title": "Obra", "author": "Autora", "pdf_file": "a.pdf",
            "epub_file": "https://x.example/a.epub", "review_status": "approved",
            "created_by": "otra", "approved_by": "otra", "is_admin": true,
            "approved_at": "2020-01-01", "submitted_by_legacy_user_id": 1},
        "edition": {"title": "Obra", "book_id": "ajeno", "is_primary": false, "id": "x"},
        "visual": null,
        "taxonomy": [{"kind": "theme", "value": "amor", "position": 0, "book_id": "ajeno"}],
        "is_admin": true,
    })
}

#[tokio::test]
async fn every_write_needs_a_session() {
    let h = start(true, |_, _, _| None).await;
    for (method, uri) in [
        ("GET", "/api/editor/identities"),
        ("GET", "/api/editor/books/b1"),
        ("POST", "/api/editor/books"),
        ("PUT", "/api/editor/books/b1"),
        ("DELETE", "/api/editor/books/b1"),
        ("POST", "/api/editor/books/b1/editions"),
        (
            "PUT",
            "/api/editor/editions/33333333-3333-4333-8333-333333333333/visual",
        ),
    ] {
        let (status, _) = h.send(method, uri, json!({}), false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn invalid_input_never_reaches_supabase() {
    let h = start(true, |_, _, _| None).await;
    let mut bad = Vec::new();
    for (key, value) in [
        ("id", json!("")),
        ("title", json!("  ")),
        ("synopsis", json!("a".repeat(20_001))),
        ("cover", json!("javascript:alert(1)")),
        ("cover", json!("//otro.example/a.png")),
        ("pdf_file", json!("data:text/html,x")),
        ("year", json!("2020")),
        ("author", json!(["x"])),
    ] {
        let mut body = new_book();
        body["book"][key] = value;
        bad.push(("POST", "/api/editor/books".to_owned(), body));
    }
    let mut body = new_book();
    body["taxonomy"][0]["kind"] = json!("otro");
    bad.push(("POST", "/api/editor/books".to_owned(), body));
    let mut body = new_book();
    body["visual"] = json!({"product_image_url": "http://img.example/a.jpg"});
    bad.push(("POST", "/api/editor/books".to_owned(), body));
    bad.push((
        "PUT",
        "/api/editor/editions/no-uuid/visual".to_owned(),
        json!({}),
    ));
    bad.push(("DELETE", "/api/editor/books/%20".to_owned(), Value::Null));
    for (method, uri, body) in bad {
        let (status, reply) = h.call(method, &uri, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {body}");
        assert!(reply["error"].is_string());
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn moderation_is_decided_by_the_session_profile() {
    for admin in [false, true] {
        let h = start(admin, |_, _, _| None).await;
        let (status, reply) = h.call("POST", "/api/editor/books", new_book()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["book"]["id"], "b1");
        let calls = h.calls();
        assert_eq!(
            summary(&calls),
            ["POST books", "POST book_editions", "POST book_taxonomy"]
        );
        // Un alta nunca puede sobrescribir otra fila.
        assert!(calls.iter().all(|c| c.prefer == "return=representation"));
        let book = &calls[0].body;
        assert_eq!(book["created_by"], USER);
        assert_eq!(book["submitted_by_legacy_user_id"], 7);
        assert!(book.get("is_admin").is_none());
        if admin {
            assert_eq!(book["review_status"], "approved");
            assert_eq!(book["approved_by"], USER);
            assert_eq!(book["pdf_file"], "a.pdf");
            assert_ne!(book["approved_at"], "2020-01-01");
        } else {
            assert_eq!(book["review_status"], "pending");
            for key in ["approved_by", "approved_at", "pdf_file", "epub_file"] {
                assert_eq!(book[key], Value::Null, "{key}");
            }
        }
        assert_eq!(
            calls[1].body,
            json!({"title": "Obra", "book_id": "b1", "is_primary": true})
        );
        assert_eq!(calls[2].body[0]["book_id"], "b1");
    }
}

#[tokio::test]
async fn a_failed_edition_or_tag_deletes_only_the_new_book() {
    let cases: [(Answer, u16, &str); 2] = [
        (
            |m, path, _| (m == "POST" && path == "book_editions").then(|| broken("23505")),
            500,
            "No se pudieron consultar las ediciones.",
        ),
        (
            |m, path, _| (m == "POST" && path == "book_taxonomy").then(|| broken("23505")),
            500,
            "El libro se creó, pero no se pudieron guardar sus etiquetas.",
        ),
    ];
    for (answer, code, message) in cases {
        let h = start(false, answer).await;
        let (status, reply) = h.call("POST", "/api/editor/books", new_book()).await;
        assert_eq!(
            (status.as_u16(), &reply),
            (code, &json!({"error": message}))
        );
        let calls = h.calls();
        let deletes: Vec<&Call> = calls.iter().filter(|c| c.method == "DELETE").collect();
        assert_eq!(deletes.len(), 1);
        assert_eq!(deletes[0].path, "books");
        assert_eq!(deletes[0].query, format!("id=eq.b1&created_by=eq.{USER}"));
    }
}

#[tokio::test]
async fn a_rejected_book_is_not_deleted_and_hides_details() {
    let h = start(true, |_, _, _| Some(broken("23505"))).await;
    let (status, reply) = h.call("POST", "/api/editor/books", new_book()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(reply, json!({"error": "No se pudo crear el libro."}));
    assert_eq!(summary(&h.calls()), ["POST books"]);
}

#[tokio::test]
async fn missing_editions_schema_is_reported_as_503() {
    let h = start(true, |_, _, _| Some(broken("PGRST205"))).await;
    let (status, reply) = h
        .send("GET", "/api/editor/books/b1/editions", Value::Null, false)
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        reply["error"]
            .as_str()
            .unwrap()
            .starts_with("Falta activar")
    );
}

#[tokio::test]
async fn editions_are_public_and_ordered() {
    let h = start(false, |_, _, _| None).await;
    let (status, reply) = h
        .send("GET", "/api/editor/books/b1/editions", Value::Null, false)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["editions"][0]["id"], EDITION);
    let query = &h.calls()[0].query;
    assert!(query.contains("book_id=eq.b1"));
    assert!(query.contains("order=is_primary.desc,year.desc.nullslast,created_at.asc"));
}

#[tokio::test]
async fn a_failed_texture_deletes_only_the_new_edition() {
    let h = start(true, |_, path, _| {
        (path == "book_edition_visuals").then(|| broken("23514"))
    })
    .await;
    let body = json!({"edition": {"title": "Otra", "is_primary": true}, "visual": visual()});
    let (status, reply) = h.call("POST", "/api/editor/books/b1/editions", body).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        reply["error"],
        "No se pudieron guardar las texturas de esta edición."
    );
    let calls = h.calls();
    assert_eq!(
        summary(&calls),
        [
            "POST book_editions",
            "POST book_edition_visuals",
            "DELETE book_editions"
        ]
    );
    assert_eq!(calls[0].body["is_primary"], false);
    assert!(calls[1].prefer.contains("resolution=merge-duplicates"));
    assert!(calls[1].query.contains("on_conflict=edition_id"));
    assert_eq!(calls[2].query, format!("id=eq.{EDITION}&book_id=eq.b1"));
}

#[tokio::test]
async fn only_administrators_manage_existing_books() {
    let h = start(false, |_, _, _| None).await;
    let patch = json!({"patch": {"title": "T", "author": "A"}, "edition": {}, "taxonomy": []});
    let visual_uri = format!("/api/editor/editions/{EDITION}/visual");
    for (method, uri, body, message) in [
        (
            "PUT",
            "/api/editor/books/b1",
            patch,
            "Solo una administradora puede editar libros.",
        ),
        (
            "DELETE",
            "/api/editor/books/b1",
            Value::Null,
            "Solo una administradora puede eliminar libros.",
        ),
        (
            "POST",
            "/api/editor/books/b1/editions",
            json!({"edition": {}}),
            "Solo una administradora puede añadir ediciones.",
        ),
        (
            "PUT",
            visual_uri.as_str(),
            json!({"visual": visual()}),
            "Solo una administradora puede guardar las texturas.",
        ),
    ] {
        let (status, reply) = h.call(method, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply["error"], message);
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn deleting_is_limited_to_one_existing_id() {
    let h = start(true, |_, _, _| None).await;
    let (status, reply) = h.call("DELETE", "/api/editor/books/b1", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply, json!({"ok": true, "deleted": true, "id": "b1"}));
    let calls = h.calls();
    assert_eq!(summary(&calls), ["GET books", "DELETE books"]);
    assert_eq!(calls[1].query, "id=eq.b1");

    let h = start(true, |_, _, _| Some(list(json!([])))).await;
    let (status, reply) = h.call("DELETE", "/api/editor/books/b1", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(reply["error"], "No encontramos ese libro.");
    assert_eq!(summary(&h.calls()), ["GET books"]);
}

#[tokio::test]
async fn editing_keeps_the_primary_edition_details() {
    let h = start(true, |method, path, _| {
        (method == "GET" && path == "book_editions").then(|| {
            list(
                json!([{"id": EDITION, "title": "  ÓBRA! ", "edition_label": "Coleccionista",
                "binding": "Tapa dura", "publication_date": null, "source_url": ""}]),
            )
        })
    })
    .await;
    let body = json!({
        "patch": {"title": "Obra nueva", "author": "A", "id": "otro", "review_status": "pending"},
        "edition": {"edition_label": "Edición principal", "binding": null,
            "publication_date": "2021", "source_url": "https://x.example/1"},
        "taxonomy": [{"kind": "theme", "value": "amor", "position": 0}],
    });
    let (status, _) = h.call("PUT", "/api/editor/books/b1", body).await;
    assert_eq!(status, StatusCode::OK);
    let calls = h.calls();
    assert_eq!(
        summary(&calls),
        [
            "GET books",
            "PATCH books",
            "GET book_editions",
            "PATCH book_editions",
            "DELETE book_taxonomy",
            "POST book_taxonomy"
        ]
    );
    assert_eq!(calls[1].body, json!({"title": "Obra nueva", "author": "A"}));
    let edition = &calls[3].body;
    // El título antiguo coincidía con el de la obra: se toma el nuevo.
    assert_eq!(edition["title"], "Obra");
    assert_eq!(edition["edition_label"], "Coleccionista");
    assert_eq!(edition["binding"], "Tapa dura");
    assert_eq!(edition["publication_date"], "2021");
    assert_eq!(edition["source_url"], "https://x.example/1");
    assert_eq!(
        (&edition["year"], &edition["isbn"]),
        (&json!("2020"), &json!("9781"))
    );
    assert_eq!(calls[3].query, format!("id=eq.{EDITION}"));
    assert_eq!(calls[4].query, "book_id=eq.b1");
}

#[tokio::test]
async fn identities_read_past_a_thousand_rows() {
    // El servidor entrega como mucho 1.000 filas y avanza por `id`.
    let h = start(true, |_, path, query| {
        let from = match query.split("id=gt.").nth(1) {
            Some(last) => last.split('&').next().unwrap().parse::<u32>().unwrap() + 1,
            None => 0,
        };
        let page: Vec<Value> = (from..2300)
            .take(1000)
            .map(|i| json!({"id": format!("{i:06}"), "title": format!("T{i}"), "book_id": path}))
            .collect();
        Some(list(json!(page)))
    })
    .await;
    let (status, reply) = h.call("GET", "/api/editor/identities", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    for table in ["books", "editions"] {
        assert_eq!(reply[table]["rows"].as_array().unwrap().len(), 2300);
        assert_eq!(reply[table]["rows"][2299][0], "002299");
        assert_eq!(reply[table]["columns"][0], "id");
    }
    let calls = h.calls();
    assert_eq!(calls.len(), 8);
    assert!(calls.iter().all(|c| c.query.contains("order=id.asc")));

    let (_, reply) = h
        .call("GET", "/api/editor/identities?only=books", Value::Null)
        .await;
    assert_eq!(reply["books"]["columns"], json!(["id", "title", "author"]));
    assert!(reply.get("editions").is_none());
    assert!(h.calls().iter().all(|c| c.path == "books"));
}

#[tokio::test]
async fn a_partial_catalogue_is_an_error() {
    let h = start(true, |_, path, query| {
        (path == "books" && query.contains("id=gt.")).then(|| broken("57014"))
    })
    .await;
    let (status, reply) = h.call("GET", "/api/editor/identities", Value::Null).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        reply,
        json!({"error": "No se pudo comparar el archivo con el catálogo actual."})
    );
}
