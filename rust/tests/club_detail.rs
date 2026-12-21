//! Ficha del club: bloqueo de spoilers en el servidor, privacidad y fallos.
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

const TOKEN: &str = "aaa.bbb.ccc";
const ME: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";

#[derive(Clone, Copy)]
struct Setup {
    role: &'static str,
    status: &'static str,
    unlocked_fails: bool,
}

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<(String, String)>>>,
    server: tokio::task::JoinHandle<()>,
}

async fn start(setup: Setup) -> Harness {
    let log = Arc::new(Mutex::new(Vec::new()));
    let record = log.clone();
    let handler = move |OriginalUri(uri): OriginalUri,
                        headers: HeaderMap,
                        RawQuery(q): RawQuery| {
        let log = record.clone();
        async move {
            let path = uri.path().to_owned();
            let query = q.unwrap_or_default();
            log.lock().unwrap().push((path.clone(), query.clone()));
            if headers.get("authorization").and_then(|v| v.to_str().ok())
                != Some(&format!("Bearer {TOKEN}"))
            {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            let post = |id: i64, reading: Value, channel: &str, chapter: Value, text: &str| {
                json!({
                    "id": id, "club_id": 5, "reading_id": reading, "user_id": OTHER, "channel": channel,
                    "chapter_number": chapter, "content": text, "quote_text": null, "image_path": "5/foto.png",
                    "contains_spoilers": false, "parent_post_id": null, "created_at": format!("2026-12-0{id}T10:00:00Z"),
                })
            };
            match path.as_str() {
                "/auth/v1/user" => Json(json!({"id": ME})).into_response(),
                "/rest/v1/profiles" => Json(json!([
                    {"id": ME, "legacy_id": null, "username": "yo", "avatar": "a.png"},
                    {"id": OTHER, "legacy_id": null, "username": "otra", "avatar": "b.png"},
                ])).into_response(),
                "/rest/v1/reading_clubs" => Json(json!([{
                    "id": 5, "owner_id": OTHER, "name": "Club", "visibility": "public", "current_book_id": "b1",
                    "banner_url": "", "icon_url": "", "invite_code": "SECRETO", "reading_plan_unlocked_chapter": 2,
                }])).into_response(),
                "/rest/v1/reading_club_members" if query.contains(&format!("user_id=eq.{ME}")) => Json(json!([
                    {"club_id": 5, "user_id": ME, "role": setup.role, "status": setup.status, "current_chapter": 3},
                ])).into_response(),
                "/rest/v1/reading_club_members" => Json(json!([
                    {"club_id": 5, "user_id": OTHER, "role": "owner", "status": "active", "current_chapter": 9},
                    {"club_id": 5, "user_id": ME, "role": setup.role, "status": "active", "current_chapter": 3},
                ])).into_response(),
                "/rest/v1/books" => Json(json!([{"id": "b1", "title": "Libro"}])).into_response(),
                "/rest/v1/reading_club_chapters" => Json(json!([{"chapter_number": 1}, {"chapter_number": 2}, {"chapter_number": 3}])).into_response(),
                "/rest/v1/reading_club_posts" => Json(json!([
                    post(4, json!(77), "chapter", json!(3), "Spoiler del capítulo 3"),
                    post(3, json!(77), "chapter", json!(2), "Comentario del capítulo 2"),
                    post(2, json!(77), "general", Value::Null, "Hola a todas"),
                    post(1, json!(60), "general", Value::Null, "Lectura anterior"),
                ])).into_response(),
                "/rest/v1/reading_club_post_reactions" => Json(json!([
                    {"post_id": 4, "user_id": ME, "reaction": "heart"}, {"post_id": 3, "user_id": OTHER, "reaction": "leaf"},
                ])).into_response(),
                "/rest/v1/reading_club_meetings" | "/rest/v1/reading_club_member_achievements" => Json(json!([])).into_response(),
                "/rest/v1/rpc/reading_club_unlocked_chapter" if setup.unlocked_fails => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                "/rest/v1/rpc/reading_club_unlocked_chapter" => Json(json!(3)).into_response(),
                "/rest/v1/rpc/reading_club_bookshelf" => Json(json!([
                    {"reading_id": 77, "reading_status": "current", "book_id": "b1", "book_title": "Libro", "reviews": []},
                    {"reading_id": 60, "reading_status": "past", "book_id": "b0", "reviews": [{"profile_id": OTHER, "score": 4}]},
                ])).into_response(),
                "/rest/v1/rpc/reading_club_general_unread_count" => Json(json!(2)).into_response(),
                "/rest/v1/rpc/reader_book_latest_updates" => StatusCode::NOT_FOUND.into_response(),
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, Router::new().fallback(any(handler)))
            .await
            .unwrap()
    });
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
    async fn get(&self, uri: &str, auth: bool) -> (StatusCode, Value) {
        let mut request = Request::builder().uri(uri);
        if auth {
            request = request.header("authorization", format!("Bearer {TOKEN}"));
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
}

fn member(role: &'static str) -> Setup {
    Setup {
        role,
        status: "active",
        unlocked_fails: false,
    }
}

#[tokio::test]
async fn members_never_receive_future_chapter_text() {
    // Capítulo propio 3, pero el plan del club solo ha abierto hasta el 2 (RPC caída → columna guardada).
    let h = start(Setup {
        unlocked_fails: true,
        ..member("member")
    })
    .await;
    let (status, data) = h.get("/api/me/clubs/5", true).await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["club"]["unlocked_chapter"], 2);
    let posts = data["posts"].as_array().unwrap();
    let ids: Vec<i64> = posts.iter().map(|p| p["id"].as_i64().unwrap()).collect();
    assert_eq!(
        ids,
        [2, 3, 4],
        "solo la lectura actual, del más antiguo al más reciente"
    );
    let locked = &posts[2];
    assert_eq!(
        (
            locked["locked"].clone(),
            locked["content"].clone(),
            locked["image_url"].clone()
        ),
        (json!(true), json!(""), json!(""))
    );
    assert_eq!(
        (locked["heart_count"].clone(), locked["liked_by_me"].clone()),
        (json!(0), json!(false))
    );
    assert!(!data.to_string().contains("Spoiler del capítulo 3"));
    assert_eq!(posts[1]["content"], "Comentario del capítulo 2");
    assert_eq!(posts[1]["leaf_count"], 1);
    assert!(
        posts[1]["image_url"]
            .as_str()
            .unwrap()
            .ends_with("/storage/v1/object/public/club-media/5/foto.png")
    );
    assert_eq!(posts[0]["profile"]["username"], "otra");
    assert_eq!(
        data["club"]["invite_code"], "SECRETO",
        "las socias pueden invitar"
    );
    assert_eq!(data["generalUnreadCount"], 2);
    assert_eq!(
        data["library"][1]["reviews"][0]["profile"]["username"],
        "otra"
    );
    assert!(
        data["members"][0]["latest_book_update"].is_null(),
        "si falla la RPC de actualizaciones, se sigue"
    );
}

#[tokio::test]
async fn reaching_the_chapter_unlocks_it() {
    let h = start(member("member")).await;
    let (_, data) = h.get("/api/me/clubs/5", true).await;
    h.server.abort();
    assert_eq!(data["club"]["unlocked_chapter"], 3);
    assert_eq!(data["posts"][2]["content"], "Spoiler del capítulo 3");
    assert_eq!(data["posts"][2]["liked_by_me"], true);
}

#[tokio::test]
async fn moderators_see_every_chapter() {
    let h = start(Setup {
        unlocked_fails: true,
        ..member("moderator")
    })
    .await;
    let (_, data) = h.get("/api/me/clubs/5", true).await;
    h.server.abort();
    assert_eq!(data["posts"][2]["content"], "Spoiler del capítulo 3");
    assert!(data["posts"][2].get("locked").is_none());
}

#[tokio::test]
async fn non_members_get_only_the_cover_without_invite_code() {
    let h = start(Setup {
        status: "left",
        ..member("member")
    })
    .await;
    let (status, data) = h.get("/api/me/clubs/5", true).await;
    let calls = h.log.lock().unwrap().clone();
    h.server.abort();
    assert_eq!(status, StatusCode::OK);
    assert!(data["membership"].is_null());
    assert_eq!(data["club"]["book"]["title"], "Libro");
    assert!(data["club"].get("invite_code").is_none());
    assert_eq!(
        (data["posts"].clone(), data["members"].clone()),
        (json!([]), json!([]))
    );
    assert!(
        !calls
            .iter()
            .any(|(p, _)| p == "/rest/v1/reading_club_posts"),
        "no se piden mensajes de un club ajeno"
    );
}

#[tokio::test]
async fn invalid_ids_and_missing_sessions_are_rejected() {
    let h = start(member("member")).await;
    for uri in ["/api/me/clubs/0", "/api/me/clubs/abc", "/api/me/clubs/-3"] {
        assert_eq!(h.get(uri, true).await.0, StatusCode::BAD_REQUEST, "{uri}");
    }
    assert_eq!(
        h.get("/api/me/clubs/5", false).await.0,
        StatusCode::UNAUTHORIZED
    );
    h.server.abort();
}
