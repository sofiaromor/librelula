//! Ficha, sagas, descubrimiento y autores: con y sin sesión, contra Supabase simulado.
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
const EDITION: &str = "22222222-2222-4222-8222-222222222222";

struct Call {
    method: String,
    path: String,
    query: String,
    prefer: String,
    auth: bool,
    body: Value,
}

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
}

fn pg(status: u16, code: &str, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"code": code, "message": message, "details": "detalle interno"})),
    )
        .into_response()
}

fn ok(value: Value) -> Response {
    Json(value).into_response()
}

/// Deshace la codificación de la URL para comparar filtros legibles.
fn decode(query: &str) -> String {
    let bytes = query.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                out.push(u8::from_str_radix(&query[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

async fn start(answer: fn(&str, &str, &str) -> Response) -> Harness {
    let log: Arc<Mutex<Vec<Call>>> = Arc::default();
    let seen = log.clone();
    let upstream = Router::new().fallback(
        move |method: Method, uri: Uri, RawQuery(q): RawQuery, headers: HeaderMap, body: String| {
            let seen = seen.clone();
            async move {
                assert_eq!(headers["apikey"], "sb_publishable_test");
                let auth = headers.get("authorization").is_some();
                if auth {
                    assert_eq!(headers["authorization"], format!("Bearer {TOKEN}"));
                }
                match uri.path() {
                    "/auth/v1/user" => return ok(json!({"id": USER})),
                    "/rest/v1/profiles" => return ok(json!([{"id": USER, "legacy_id": 7}])),
                    _ => {}
                }
                let path = uri.path().replace("/rest/v1/", "");
                let query = decode(&q.unwrap_or_default());
                let reply = answer(method.as_str(), &path, &query);
                seen.lock().unwrap().push(Call {
                    method: method.to_string(),
                    path,
                    query,
                    prefer: headers
                        .get("prefer")
                        .map(|v| v.to_str().unwrap().to_owned())
                        .unwrap_or_default(),
                    auth,
                    body: serde_json::from_str(&body).unwrap_or(Value::Null),
                });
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
        let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        assert!(!body.to_string().contains("detalle interno"));
        (status, body)
    }
    async fn get(&self, uri: &str, auth: bool) -> (StatusCode, Value) {
        self.send("GET", uri, Value::Null, auth).await
    }
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}

const DISCOVERY: &str = "/api/explore/discovery?today=2027-01-10&week_ago=2027-01-03T10:00:00.000Z";

fn catalog(_: &str, path: &str, query: &str) -> Response {
    let book = |id: i64, author: &str, genre: &str| {
        json!({"id": id, "title": format!("Libro {id}"), "author": author, "genre": genre,
            "created_at": format!("2026-12-{id:02}"), "cover": "obra.jpg", "pages": 300})
    };
    match path {
        "books" if query.contains("limit=6") => ok(json!([book(1, "Ana", "Fantasía")])),
        "books" if query.contains("limit=180") => ok(json!([
            book(1, "Ana", "Fantasía"),
            book(2, "Bea", "[\"Terror\", 'Romance']"),
            book(3, "Carla", "Ensayo"),
            book(4, "Ana", "Poesía")
        ])),
        "books" if query.contains("author=ilike") => ok(json!([book(1, "Ana", "Fantasía")])),
        "books" if query.contains(r#"id=in.("5")"#) => ok(json!([book(5, "Eva", "Romance")])),
        "books" => ok(json!([
            book(1, "Ana", "Fantasía"),
            book(5, "Eva", "Romance")
        ])),
        "book_reviews" => ok(json!([{"book_id": 5, "rating": 5}, {"book_id": 1, "rating": null}])),
        "user_books" => ok(json!([{"book_id": 5, "score": 5, "status": "completed"}])),
        "book_taxonomy" => ok(json!([{"book_id": 5, "value": " Oscuro "},
            {"book_id": 3, "value": "oscuro"}])),
        "book_editions" => ok(json!([
            {"id": "a", "book_id": 1, "publication_date": "01/03/2027", "pages": 0},
            {"id": "b", "book_id": 1, "publication_date": "2027-02-31", "cover": "nueva.jpg",
                "publisher": "Sello", "title": "Bolsillo"},
            {"id": "c", "book_id": 5, "publication_date": "2027-01-09"},
            {"id": "d", "book_id": 5, "publication_date": "pronto"}
        ])),
        "book_release_alerts" => ok(json!([{"edition_id": EDITION}, {"edition_id": null}])),
        "book_edition_visuals" => ok(json!([{"edition_id": EDITION}])),
        _ => ok(json!([])),
    }
}

fn broken(_: &str, _: &str, _: &str) -> Response {
    pg(500, "XX000", "detalle interno")
}

#[tokio::test]
async fn invalid_input_never_reaches_supabase() {
    let h = start(catalog).await;
    let long = "a".repeat(301);
    let many: String = (0..25).map(|i| format!("key=k{i}&")).collect();
    let too_many: Vec<String> = (0..101).map(|i| i.to_string()).collect();
    for uri in [
        format!("/api/explore/sagas?name={long}"),
        format!("/api/explore/sagas?{many}"),
        "/api/explore/discovery?today=hoy&week_ago=x".to_owned(),
        "/api/explore/authors?name=%20&today=2027-01-01".to_owned(),
        format!("/api/explore/authors?name={long}&today=2027-01-01"),
        format!("/api/explore/user-books?book_id={long}"),
    ] {
        let (status, _) = h.get(&uri, true).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
    }
    for body in [
        json!({"book_ids": too_many}),
        json!({"book_ids": [""]}),
        json!({"edition_ids": ["x),id.neq.(1"]}),
        json!({}),
    ] {
        let (status, _) = h.send("POST", "/api/explore/visuals", body, false).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let uri = "/api/explore/release-alerts/no-es-uuid";
    let (status, body) = h.send("PUT", uri, json!({"active": true}), true).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "No se pudo activar el aviso de lanzamiento.");
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn visitors_get_public_data_without_personal_queries() {
    let h = start(catalog).await;
    let (status, body) = h.get(DISCOVERY, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["recommendations"], json!([]));
    assert_eq!(body["recommendations_authenticated"], false);
    assert_eq!(body["recommendations_ready"], false);
    let (_, alerts) = h.get("/api/explore/release-alerts", false).await;
    assert_eq!(
        alerts,
        json!({"ok": true, "authenticated": false, "edition_ids": []})
    );
    let (_, mine) = h.get("/api/explore/user-books?book_id=1", false).await;
    assert_eq!(
        mine,
        json!({"ok": true, "authenticated": false, "rows": []})
    );
    let calls = h.calls();
    assert!(calls.iter().all(|c| !c.auth));
    assert!(
        calls
            .iter()
            .all(|c| !["user_books", "book_release_alerts", "profiles"].contains(&c.path.as_str()))
    );
    assert!(
        calls
            .iter()
            .filter(|c| c.path == "books")
            .all(|c| c.query.contains("review_status=eq.approved"))
    );

    let uri = "/api/explore/release-alerts/22222222-2222-4222-8222-222222222222";
    let (status, body) = h.send("PUT", uri, json!({"active": true}), false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        body["error"],
        "Inicia sesión para guardar este lanzamiento en Esperados."
    );
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn discovery_ranks_like_the_web() {
    let h = start(catalog).await;
    let (status, body) = h.get(DISCOVERY, true).await;
    assert_eq!(status, StatusCode::OK);
    let ids = |key: &str| -> Vec<i64> {
        body[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["id"].as_i64().unwrap())
            .collect()
    };
    // Reseñas de la semana primero; lo último no se repite.
    assert_eq!(ids("weekly"), [5, 1]);
    assert_eq!(body["weekly"][0]["weekly_score"], 3);
    // El 31 de febrero pasa a marzo, como en JavaScript; cada libro una vez.
    assert_eq!(ids("upcoming"), [1]);
    assert_eq!(body["upcoming"][0]["edition_id"], "a");
    assert_eq!(body["upcoming"][0]["publication_date"], "2027-03-01");
    assert_eq!(body["upcoming"][0]["cover"], "obra.jpg");
    // Ya leído el 5: quedan romance (2), la vibra (3); el 1 y el 4 no coinciden.
    assert_eq!(ids("recommendations"), [2, 3]);
    assert_eq!(body["recommendations"][0]["recommendation_score"], 6);
    assert_eq!(
        body["recommendations"][0]["recommendation_reason"],
        "Porque disfrutas Romance"
    );
    assert_eq!(
        body["recommendations"][1]["recommendation_reason"],
        "Por la vibra «oscuro»"
    );
    assert_eq!(body["recommendations_ready"], true);
    let calls = h.calls();
    assert!(calls.iter().all(|c| c.auth));
    let mine = calls.iter().find(|c| c.path == "user_books").unwrap();
    assert!(mine.query.contains("legacy_user_id=eq.7"));
    let reviews = calls.iter().find(|c| c.path == "book_reviews").unwrap();
    assert!(
        reviews
            .query
            .contains("created_at=gte.2027-01-03T10:00:00.000Z&limit=1000")
    );
}

#[tokio::test]
async fn saga_and_author_filters_are_escaped() {
    let h = start(catalog).await;
    let uri = "/api/explore/sagas?key=a%22%2Cb&key=c&name=100%25_de%2C(x)";
    let (status, body) = h.get(uri, false).await;
    assert_eq!(status, StatusCode::OK);
    // Dos consultas con los mismos libros: sin duplicados.
    assert_eq!(body["books"].as_array().unwrap().len(), 2);
    let calls = h.calls();
    assert_eq!(calls.len(), 2);
    assert!(
        calls
            .iter()
            .any(|c| c.query.contains(r#"saga_key=in.("a\",b","c")"#))
    );
    assert!(
        calls
            .iter()
            .any(|c| c.query.contains(r"saga_name=ilike.100\%\_de,(x)"))
    );
    assert!(calls.iter().all(|c| c.query.contains("limit=200")));

    let uri = "/api/explore/authors?name=An_a&today=2027-01-10";
    let (status, body) = h.get(uri, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["author"], "Ana");
    let upcoming = body["upcoming"].as_array().unwrap();
    assert_eq!(upcoming.len(), 2);
    assert_eq!(upcoming[0]["edition_id"], "a");
    assert_eq!(upcoming[0]["pages"], 300);
    assert_eq!(upcoming[1]["edition_title"], "Bolsillo");
    assert_eq!(upcoming[1]["publisher"], "Sello");
    assert_eq!(upcoming[1]["publication_date"], "2027-03-03");
    assert_eq!(upcoming[1]["publication_date_label"], "2027-02-31");
    let calls = h.calls();
    assert!(calls[0].query.contains(r"author=ilike.An\_a"));
    assert!(calls[0].query.contains("review_status=eq.approved"));
    assert!(calls[1].query.contains(r#"book_id=in.("1")"#));
}

#[tokio::test]
async fn alerts_and_library_are_limited_to_the_owner() {
    let h = start(catalog).await;
    let (_, body) = h.get("/api/explore/release-alerts", true).await;
    assert_eq!(body["edition_ids"], json!([EDITION]));
    let uri = format!("/api/explore/release-alerts/{EDITION}");
    let body_in = json!({"active": true, "legacy_user_id": 99});
    let (status, body) = h.send("PUT", &uri, body_in, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"ok": true, "active": true, "edition_id": EDITION})
    );
    h.send("PUT", &uri, json!({"active": false}), true).await;
    h.get("/api/explore/user-books?book_id=1", true).await;
    let calls = h.calls();
    assert_eq!(calls[1].method, "POST");
    assert_eq!(
        calls[1].body,
        json!({"legacy_user_id": 7, "edition_id": EDITION})
    );
    assert!(calls[1].prefer.contains("resolution=merge-duplicates"));
    assert_eq!(calls[2].method, "DELETE");
    assert!(calls[2].query.contains("legacy_user_id=eq.7"));
    assert!(calls[2].query.contains(&format!("edition_id=eq.{EDITION}")));
    assert!(
        calls[3]
            .query
            .contains("legacy_user_id=eq.7&order=id.desc&book_id=eq.1")
    );
}

#[tokio::test]
async fn visuals_batch_editions_and_report_missing_schema() {
    let h = start(|method, path, query| match path {
        "book_editions" => ok(json!([{"id": EDITION, "book_id": "1"}])),
        "book_edition_visuals" => pg(404, "PGRST205", "no table book_edition_visuals"),
        _ => catalog(method, path, query),
    })
    .await;
    let uri = "/api/explore/visuals";
    let (status, body) = h.send("POST", uri, json!({"book_ids": ["1"]}), false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["visuals_status"], "missing");
    assert_eq!(body["editions"][0]["id"], EDITION);
    let calls = h.calls();
    assert!(
        calls[0]
            .query
            .contains("order=is_primary.desc,created_at.asc")
    );
    assert!(
        calls[1]
            .query
            .contains(&format!(r#"edition_id=in.("{EDITION}")"#))
    );

    let h = start(catalog).await;
    let (_, body) = h
        .send("POST", uri, json!({"edition_ids": [EDITION]}), true)
        .await;
    assert_eq!(body["visuals_status"], "ok");
    assert_eq!(body["visuals"][0]["edition_id"], EDITION);
    assert!(h.calls()[0].auth);
}

#[tokio::test]
async fn supabase_errors_become_our_messages() {
    let h = start(broken).await;
    for (uri, message) in [
        (
            "/api/explore/sagas?key=a",
            "No se pudieron cargar los libros de esta saga.",
        ),
        (
            DISCOVERY,
            "No se pudieron cargar los últimos libros añadidos.",
        ),
        (
            "/api/explore/release-alerts",
            "No se pudieron consultar tus libros esperados.",
        ),
        (
            "/api/explore/user-books",
            "No se pudo consultar tu biblioteca.",
        ),
        (
            "/api/explore/authors?name=Ana&today=2027-01-01",
            "No se pudo cargar la bibliografía de este autor.",
        ),
    ] {
        let (status, body) = h.get(uri, true).await;
        assert!(status.is_server_error(), "{uri}");
        assert_eq!(body["error"], message, "{uri}");
    }
    let uri = format!("/api/explore/release-alerts/{EDITION}");
    let (_, body) = h.send("PUT", &uri, json!({"active": false}), true).await;
    assert_eq!(body["error"], "No se pudo quitar el libro de Esperados.");
    let (_, body) = h
        .send(
            "POST",
            "/api/explore/visuals",
            json!({"book_ids": ["1"]}),
            true,
        )
        .await;
    assert_eq!(body["error"], "No se pudieron cargar las ediciones.");

    let h = start(|_, _, _| pg(404, "42P01", "no existe")).await;
    let (_, body) = h.get("/api/explore/release-alerts", true).await;
    assert_eq!(
        body["error"],
        "Falta activar los libros esperados en Supabase."
    );
}
