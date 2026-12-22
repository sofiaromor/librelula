//! Resumen y ajustes del perfil contra un Supabase simulado.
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
const ME: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
const COLLECTION: &str = "33333333-3333-4333-8333-333333333333";

/// (método, tabla, consulta sin codificar, cuerpo)
type Call = (String, String, String, Value);
type Answer = fn(&str, &str, &str, &Value) -> Option<Response>;

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
}

fn broken() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"message": "detalle interno"})),
    )
        .into_response()
}

fn rows(value: Value) -> Response {
    Json(value).into_response()
}

fn decode(query: &str) -> String {
    let bytes = query.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&query[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

/// Datos por defecto de una persona con un libro en cada sección.
fn normal(method: &str, table: &str, query: &str, body: &Value) -> Response {
    if method == "HEAD" {
        let total = if query.contains("following_id=eq.") {
            3
        } else {
            4
        };
        return ([("content-range", format!("*/{total}"))], "").into_response();
    }
    if method == "PATCH" {
        return rows(json!([{"id": ME}]));
    }
    if method == "POST" {
        return rows(body.clone());
    }
    if method == "DELETE" {
        return rows(json!([
            {"id": 7, "legacy_user_id": 5, "book_id": "viejo", "sort_order": 0}
        ]));
    }
    rows(match table {
        "profiles" if query.contains("id=in.") => json!([{"id": OTHER, "legacy_id": 9}]),
        "profiles" if query.contains(OTHER) => json!([{"id": OTHER, "legacy_id": 9}]),
        "profiles" => json!([{"id": ME, "legacy_id": 5, "is_admin": false}]),
        "user_follows" => json!([{"following_id": OTHER}]),
        "user_books" if query.contains("select=book_id&") => json!([{"book_id": "b1"}]),
        "user_books" if query.contains("in.(\"9\")") => {
            json!([{"legacy_user_id": 9, "book_id": "b4"}])
        }
        "user_books" => json!([{"id": 1, "book_id": "b1"}]),
        "reading_progress_log" => json!([{"created_at": "2026-12-01"}]),
        "profile_favorite_books" => json!([{"book_id": "b2"}]),
        "profile_favorite_authors" => json!([{"author_name": "Ana"}]),
        "reading_club_member_achievements" => json!([{"id": 1, "club_id": 8}]),
        "reading_clubs" => json!([{"id": 8, "name": "Club"}]),
        "reader_collections" => json!([{"id": COLLECTION, "title": "Mía"}]),
        "reader_collection_books" => json!([{"collection_id": COLLECTION, "book_id": "b3"}]),
        "books" => json!([{"id": "b1"}, {"id": "b2"}]),
        other => panic!("tabla inesperada: {other}"),
    })
}

async fn start(answer: Answer) -> Harness {
    let log: Arc<Mutex<Vec<Call>>> = Arc::default();
    let seen = log.clone();
    let upstream = Router::new().fallback(
        move |method: Method, uri: Uri, RawQuery(q): RawQuery, headers: HeaderMap, body: String| {
            let seen = seen.clone();
            async move {
                assert_eq!(headers["apikey"], "sb_publishable_test");
                assert_eq!(headers["authorization"], format!("Bearer {TOKEN}"));
                if uri.path() == "/auth/v1/user" {
                    return rows(json!({"id": ME}));
                }
                let table = uri.path().replace("/rest/v1/", "");
                let query = decode(&q.unwrap_or_default());
                let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                seen.lock().unwrap().push((
                    method.to_string(),
                    table.clone(),
                    query.clone(),
                    body.clone(),
                ));
                answer(method.as_str(), &table, &query, &body)
                    .unwrap_or_else(|| normal(method.as_str(), &table, &query, &body))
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
    async fn put(&self, route: &str, body: Value) -> (StatusCode, Value) {
        self.send("PUT", &format!("/api/me/profile/{route}"), body, true)
            .await
    }
    async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.send("GET", uri, Value::Null, true).await
    }
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
    /// Escrituras como `MÉTODO tabla`.
    fn writes(&self) -> Vec<(String, String, Value)> {
        self.calls()
            .into_iter()
            .filter(|c| c.0 != "GET")
            .map(|c| (format!("{} {}", c.0, c.1), c.2, c.3))
            .collect()
    }
}

fn names(writes: &[(String, String, Value)]) -> Vec<&str> {
    writes.iter().map(|w| w.0.as_str()).collect()
}

const ROUTES: [(&str, &str); 7] = [
    ("avatar", r#"{"avatar":"images/avatar/avatar2.png"}"#),
    ("bio", r#"{"bio":"hola"}"#),
    ("visual-settings", r#"{"settings":{}}"#),
    ("featured-collection", r#"{"collection_id":""}"#),
    ("favorite-books", r#"{"book_ids":["b1"]}"#),
    ("favorite-authors", r#"{"author_names":["Ana"]}"#),
    ("featured-books", r#"{"book_ids":["b1"]}"#),
];

#[tokio::test]
async fn everything_needs_a_session() {
    let api = start(|_, _, _, _| None).await;
    for uri in [
        "/api/me/profile/overview".to_owned(),
        format!("/api/profiles/{OTHER}/overview"),
    ] {
        let (status, _) = api.send("GET", &uri, Value::Null, false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    for (route, body) in ROUTES {
        let uri = format!("/api/me/profile/{route}");
        let body = serde_json::from_str(body).unwrap();
        let (status, _) = api.send("PUT", &uri, body, false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{route}");
    }
    assert!(api.calls().is_empty());
}

#[tokio::test]
async fn invalid_input_never_reaches_supabase() {
    let api = start(|_, _, _, _| None).await;
    for (route, body) in [
        ("avatar", json!({"avatar": "https://mala/x.png"})),
        ("bio", json!({"bio": 4})),
        ("visual-settings", json!({"settings": []})),
        ("featured-collection", json!({"collection_id": "1)or(id"})),
        ("favorite-books", json!({})),
        ("favorite-books", json!({"book_ids": [{"x": 1}]})),
        (
            "favorite-authors",
            json!({"author_names": ["a".repeat(201)]}),
        ),
        ("featured-books", json!({"book_ids": ["a\u{0}b"]})),
    ] {
        let (status, _) = api.put(route, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{route}");
    }
    let (status, body) = api.get("/api/profiles/no-es-uuid/overview").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "No se pudo abrir este perfil lector.");
    assert!(api.calls().is_empty());
}

#[tokio::test]
async fn own_overview_gathers_every_section_without_extra_queries() {
    let api = start(|_, _, _, _| None).await;
    let (status, body) = api.get("/api/me/profile/overview").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["viewer_id"], ME);
    assert_eq!(body["profile"]["id"], ME);
    assert_eq!(body["social"], json!({"followers": 3, "following": 4}));
    assert_eq!(body["achievements"]["clubs"][0]["name"], "Club");
    assert_eq!(body["collections"]["bookRows"][0]["book_id"], "b3");
    assert_eq!(body["circle"]["readingRows"][0]["book_id"], "b4");
    assert_eq!(body["authorRows"][0]["author_name"], "Ana");

    let calls = api.calls();
    let books: Vec<&Call> = calls.iter().filter(|c| c.1 == "books").collect();
    assert_eq!(books.len(), 1, "una sola consulta de libros");
    assert!(books[0].2.contains(r#"id=in.("b1","b2","b3","b4")"#));
    for call in calls.iter().filter(|c| c.1.starts_with("profile_favorite")) {
        assert!(call.2.contains("legacy_user_id=eq.5"));
    }
    assert!(calls.iter().all(|c| c.0 == "GET" || c.0 == "HEAD"));
    assert!(calls.iter().all(|c| !c.2.contains("email")));
}

#[tokio::test]
async fn another_profile_uses_their_ids_and_the_same_columns() {
    let api = start(|_, _, _, _| None).await;
    let (status, body) = api.get(&format!("/api/profiles/{OTHER}/overview")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["viewer_id"], ME);
    assert_eq!(body["profile"]["id"], OTHER);
    let calls = api.calls();
    let logs = calls
        .iter()
        .find(|c| c.1 == "reading_progress_log")
        .unwrap();
    assert!(logs.2.contains("select=created_at&legacy_user_id=eq.9"));
    let collections = calls.iter().find(|c| c.1 == "reader_collections").unwrap();
    assert!(collections.2.contains(&format!("creator_id=eq.{OTHER}")));
    assert!(collections.2.contains("is_public=eq.true"));
}

#[tokio::test]
async fn optional_sections_fail_silently_and_required_ones_do_not() {
    let soft = start(|method, table, _, _| {
        let optional = [
            "user_follows",
            "reading_club_member_achievements",
            "reader_collections",
            "profile_favorite_books",
            "profile_favorite_authors",
        ];
        (method == "HEAD" || optional.contains(&table)).then(broken)
    })
    .await;
    let (status, body) = soft.get("/api/me/profile/overview").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["social"], json!({"followers": 0, "following": 0}));
    assert_eq!(body["favoriteRows"], json!([]));
    assert_eq!(body["collections"]["rows"], json!([]));

    let cases: [(Answer, &str); 3] = [
        (
            |_, table, _, _| (table == "user_books").then(broken),
            "No se pudo cargar tu actividad de lectura.",
        ),
        (
            |_, table, _, _| (table == "reading_progress_log").then(broken),
            "No se pudo cargar tu racha de lectura.",
        ),
        (
            |_, table, _, _| (table == "books").then(broken),
            "No se pudieron cargar los libros del perfil.",
        ),
    ];
    for (answer, message) in cases {
        let (status, body) = start(answer).await.get("/api/me/profile/overview").await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["error"], message);
    }

    let hidden = start(|_, table, query, _| {
        (table == "profiles" && query.contains(OTHER)).then(|| rows(json!([])))
    })
    .await;
    let (status, body) = hidden.get(&format!("/api/profiles/{OTHER}/overview")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "No se pudo abrir este perfil lector.");
}

#[tokio::test]
async fn profile_columns_are_only_written_on_the_own_row() {
    let api = start(|_, _, _, _| None).await;
    for (route, body, expected) in [
        (
            "avatar",
            json!({"avatar": " images/avatar/avatar3.png "}),
            json!({"avatar": "images/avatar/avatar3.png"}),
        ),
        (
            "bio",
            json!({"bio": format!("  {}  ", "a".repeat(300)), "id": OTHER}),
            json!({"bio": "a".repeat(240)}),
        ),
        (
            "visual-settings",
            json!({"settings": {"avatarScale": 500}}),
            json!({"profile_visual_settings": {"avatarScale": 160, "avatarX": 0, "avatarY": 0, "coverScale": 100, "coverX": 50, "coverY": 50}}),
        ),
        (
            "featured-collection",
            json!({"collection_id": COLLECTION}),
            json!({"featured_collection_id": COLLECTION, "featured_collection": "custom", "featured_collection_title": "Mía"}),
        ),
        (
            "featured-collection",
            json!({"collection_id": ""}),
            json!({"featured_collection_id": null, "featured_collection": "favorites", "featured_collection_title": ""}),
        ),
    ] {
        let (status, answer) = api.put(route, body).await;
        assert_eq!(status, StatusCode::OK, "{route}: {answer}");
        assert_eq!(answer["profile_id"], ME);
        let writes = api.writes();
        assert_eq!(names(&writes), ["PATCH profiles"], "{route}");
        assert!(writes[0].1.contains(&format!("id=eq.{ME}")));
        assert_eq!(writes[0].2, expected);
    }
}

#[tokio::test]
async fn a_foreign_collection_or_book_changes_nothing() {
    let api = start(|method, table, _, _| {
        (method == "GET" && (table == "reader_collections" || table == "user_books"))
            .then(|| rows(json!([])))
    })
    .await;
    let (status, body) = api
        .put("featured-collection", json!({"collection_id": COLLECTION}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body["error"],
        "Solo puedes destacar una colección creada por ti."
    );
    let (status, body) = api.put("featured-books", json!({"book_ids": ["b1"]})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body["error"],
        "Solo puedes destacar libros de tu biblioteca."
    );
    // Un favorito que no existe en el catálogo tampoco borra los actuales.
    let (status, _) = api
        .put("favorite-books", json!({"book_ids": ["b1", "fantasma"]}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(api.writes().is_empty());
}

#[tokio::test]
async fn lists_are_replaced_only_for_the_owner() {
    let api = start(|_, _, _, _| None).await;
    let body = json!({"book_ids": ["b1", " b1 ", "", "b2"]});
    let (status, answer) = api.put("favorite-books", body).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["value"], json!(["b1", "b2"]));
    let writes = api.writes();
    assert_eq!(
        names(&writes),
        [
            "DELETE profile_favorite_books",
            "POST profile_favorite_books"
        ]
    );
    assert_eq!(writes[0].1, "legacy_user_id=eq.5");
    assert_eq!(
        writes[1].2[1],
        json!({"legacy_user_id": 5, "book_id": "b2", "sort_order": 1})
    );

    let many: Vec<String> = (0..20).map(|n| format!("Autora {n}")).collect();
    let (_, answer) = api
        .put("favorite-authors", json!({"author_names": many}))
        .await;
    assert_eq!(answer["value"].as_array().unwrap().len(), 10);
    api.calls();

    let (status, _) = api.put("featured-books", json!({"book_ids": []})).await;
    assert_eq!(status, StatusCode::OK);
    let writes = api.writes();
    assert_eq!(
        names(&writes),
        ["PATCH profiles", "DELETE profile_featured_books"]
    );
    assert_eq!(writes[1].1, format!("profile_id=eq.{ME}"));
}

#[tokio::test]
async fn a_failed_insert_restores_the_previous_rows() {
    let api = start(|method, _, _, body| {
        (method == "POST" && body[0]["book_id"] != "viejo").then(broken)
    })
    .await;
    for (route, table, message) in [
        (
            "favorite-books",
            "profile_favorite_books",
            "No se pudieron guardar tus favoritos.",
        ),
        (
            "featured-books",
            "profile_featured_books",
            "No se pudieron guardar los libros destacados.",
        ),
    ] {
        let (status, body) = api.put(route, json!({"book_ids": ["b1"]})).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["error"], message);
        let writes = api.writes();
        let restored = writes.last().unwrap();
        assert_eq!(restored.0, format!("POST {table}"));
        assert_eq!(
            restored.2,
            json!([{"legacy_user_id": 5, "book_id": "viejo", "sort_order": 0}])
        );
    }
}

#[tokio::test]
async fn write_errors_keep_internal_details_private() {
    let api = start(|method, _, _, _| (method != "GET").then(broken)).await;
    for (route, body) in ROUTES {
        let (status, body) = api.put(route, serde_json::from_str(body).unwrap()).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{route}");
        assert!(body["error"].as_str().unwrap().starts_with("No se "));
    }
}
