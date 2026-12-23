//! Portada personal: una sola respuesta, con la sesión de cada persona.
use axum::{
    Json, Router,
    body::Body,
    extract::RawQuery,
    http::{HeaderMap, Request, StatusCode, Uri},
    response::IntoResponse,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const TOKEN: &str = "aaa.bbb.ccc";
const ME: &str = "11111111-1111-4111-8111-111111111111";
const ANA: &str = "22222222-2222-4222-8222-222222222222";
const WEEK: &str =
    "/api/me/home?week_start=2026-12-20T23:00:00.000Z&week_end=2026-12-27T23:00:00.000Z";

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Normal,
    SectionsFail,
    NoProfile,
    AuthDown,
}

type Log = Arc<Mutex<Vec<(String, String, Value)>>>;

async fn start(mode: Mode) -> (Router, Log) {
    let log: Log = Arc::default();
    let seen = log.clone();
    let upstream = Router::new().fallback(
        move |uri: Uri, RawQuery(q): RawQuery, headers: HeaderMap, body: String| {
            let seen = seen.clone();
            async move {
                assert_eq!(headers["apikey"], "sb_publishable_test");
                if headers["authorization"] != format!("Bearer {TOKEN}") {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                let (path, q) = (uri.path().to_owned(), q.unwrap_or_default());
                let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                seen.lock().unwrap().push((path.clone(), q.clone(), body));
                let own = path == "/rest/v1/profiles" && q.contains("id=eq.");
                if path == "/auth/v1/user" {
                    if mode == Mode::AuthDown {
                        return StatusCode::SERVICE_UNAVAILABLE.into_response();
                    }
                    return Json(json!({"id": ME, "email": "yo@example.com"})).into_response();
                }
                if own && mode == Mode::NoProfile {
                    return Json(json!([])).into_response();
                }
                if !own && mode == Mode::SectionsFail {
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
                let me = json!({"id": ME, "legacy_id": 7, "username": "sofi", "display_name": "", "avatar": "default.jpg"});
                let ana = json!({"id": ANA, "legacy_id": 8, "username": "ana", "display_name": "Ana", "avatar": "fotos/ana.png"});
                Json(match path.as_str() {
                    "/rest/v1/profiles" if own => json!([me]),
                    "/rest/v1/profiles" => json!([me, ana]),
                    "/rest/v1/user_follows" => json!([{"following_id": ANA}]),
                    "/rest/v1/books" => json!([{"id": "b1", "title": "Libro", "cover": "images/b1.webp", "pages": "300"}]),
                    "/rest/v1/reading_weekly_goals" => json!([{"page_goal": 200}]),
                    "/rest/v1/reading_progress_log" if q.contains("legacy_user_id=eq.7") => json!([{"id": 1, "book_id": "b1", "pages_delta": 12, "created_at": "2026-12-21T10:00:00+00:00"}]),
                    "/rest/v1/reading_progress_log" => json!([{"id": 5, "legacy_user_id": 8, "book_id": "b1", "previous_progress": 10, "new_progress": 20.6, "pages_delta": -3, "note": " va bien ", "spoiler": true, "created_at": "2026-12-22T09:00:00+00:00"}]),
                    "/rest/v1/reader_posts" => json!([
                        {"id": 3, "author_id": ME, "body": "Hola", "book_id": null, "spoiler": false, "image_path": "yo/foto.webp", "created_at": "2026-12-22T10:00:00+00:00"},
                        {"id": 4, "author_id": "33333333-3333-4333-8333-333333333333", "body": "Oculta", "created_at": "2026-12-22T11:00:00+00:00"},
                    ]),
                    "/rest/v1/user_books" if q.contains("notes=") => json!([{"id": 9, "legacy_user_id": 8, "book_id": "b1", "score": "4.5", "notes": "Precioso", "finished_at": "2026-12-20"}]),
                    "/rest/v1/user_books" => json!([
                        {"id": 9, "legacy_user_id": 8, "book_id": "b1", "status": "reading", "progress": 20, "started_at": "2026-12-01"},
                        {"id": 10, "legacy_user_id": 8, "book_id": "no-visible", "status": "reading", "progress": 1, "started_at": "2026-12-02"},
                    ]),
                    "/rest/v1/reader_activity_likes" => json!([{"activity_key": "progress:5", "user_id": ME}, {"activity_key": "progress:5", "user_id": ANA}]),
                    "/rest/v1/reader_activity_comments" => json!([
                        {"id": 1, "activity_key": "post:3", "user_id": ANA, "body": "uno"},
                        {"id": 2, "activity_key": "post:3", "user_id": ANA, "body": "dos"},
                        {"id": 3, "activity_key": "post:3", "user_id": "desconocida", "body": "tres"},
                    ]),
                    "/rest/v1/rpc/reading_club_home_snapshot" => json!([{"club_id": 1, "club_name": "Club", "visibility": "private", "role": "owner", "current_chapter": 0, "progress": 42, "book_id": "b1", "book_title": "Libro", "next_meeting_at": "2026-12-25T00:06:00Z", "club_total": 3}]),
                    "/storage/v1/object/sign/reader-post-images" => json!([{"path": "yo/foto.webp", "signedURL": "/object/sign/reader-post-images/yo/foto.webp?token=firma", "error": null}]),
                    other => panic!("ruta inesperada {other}"),
                })
                .into_response()
            }
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    (librelula_web::app_with_catalog(client), log)
}

async fn get(app: &Router, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
    let mut request = Request::builder().uri(uri);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    if status.is_success() {
        assert_eq!(response.headers()["vary"], "Authorization");
    }
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

#[tokio::test]
async fn home_joins_every_section_like_the_web() {
    let (app, log) = start(Mode::Normal).await;
    let (status, data) = get(&app, WEEK, Some(TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(
        data["context"],
        json!({"authId": ME, "legacyId": 7, "username": "sofi", "profileUsername": "sofi", "email": "yo@example.com", "avatar": "/images/avatar/avatar1.png"})
    );
    assert_eq!(data["weekly"]["page_goal"], 200);
    assert_eq!(data["weekly"]["logs"].as_array().unwrap().len(), 1);

    let feed = data["feed"].as_array().unwrap();
    let keys: Vec<&str> = feed.iter().map(|i| i["key"].as_str().unwrap()).collect();
    assert_eq!(
        keys,
        [
            "post:3",
            "progress:5",
            "review:9",
            "status:9:reading:2026-12-01"
        ],
        "del más reciente al más antiguo, sin autoras ni libros que RLS no muestra"
    );
    assert_eq!(
        (
            &feed[0]["is_mine"],
            &feed[0]["is_friend"],
            &feed[0]["comments_count"]
        ),
        (&json!(true), &json!(false), &json!(3))
    );
    assert_eq!(feed[0]["book"], Value::Null);
    assert!(
        feed[0]["image_url"]
            .as_str()
            .unwrap()
            .ends_with("/storage/v1/object/sign/reader-post-images/yo/foto.webp?token=firma")
    );
    let comments = feed[0]["comments"].as_array().unwrap();
    assert_eq!(
        (
            comments.len(),
            &comments[0]["profile"]["username"],
            &comments[1]["profile"]["username"]
        ),
        (2, &json!("Ana"), &json!("Lectora"))
    );
    assert_eq!(
        (&feed[1]["likes"], &feed[1]["liked"], &feed[1]["is_friend"]),
        (&json!(2), &json!(true), &json!(true))
    );
    assert_eq!(
        (
            &feed[1]["progress"],
            &feed[1]["pages_delta"],
            &feed[1]["body"],
            &feed[1]["spoiler"]
        ),
        (&json!(21), &json!(0), &json!("va bien"), &json!(true))
    );
    assert_eq!(feed[2]["score"], 4.5);
    assert_eq!(feed[1]["book"]["cover"], "/images/b1.webp");

    let friends = data["friendsReading"].as_array().unwrap();
    assert_eq!(
        (friends.len(), &friends[0]["profile"]["avatar"]),
        (1, &json!("/fotos/ana.png"))
    );
    let club = &data["clubs"]["featured"];
    assert_eq!(
        (
            &data["clubs"]["total"],
            &club["id"],
            &club["current_chapter"],
            &club["meeting"]["title"]
        ),
        (
            &json!(3),
            &json!("1"),
            &json!(1),
            &json!("Reunión del club")
        )
    );

    let calls = log.lock().unwrap().clone();
    let week = calls
        .iter()
        .find(|(p, q, _)| p.ends_with("reading_progress_log") && q.contains("legacy_user_id=eq.7"))
        .unwrap();
    assert!(
        week.1.contains("created_at=gte.2026-12-20T23")
            && week.1.contains("created_at=lt.2026-12-27T23"),
        "{}",
        week.1
    );
}

#[tokio::test]
async fn a_failed_section_is_empty_but_the_rest_still_loads() {
    let (app, _) = start(Mode::SectionsFail).await;
    let (status, data) = get(&app, WEEK, Some(TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(
        (&data["feed"], &data["friendsReading"], &data["weekly"]),
        (
            &json!([]),
            &json!([]),
            &json!({"page_goal": 150, "logs": []})
        )
    );
    assert_eq!(
        data["clubs"],
        json!({"total": 0, "items": [], "featured": null})
    );
}

#[tokio::test]
async fn session_profile_and_week_are_required() {
    let (app, log) = start(Mode::Normal).await;
    for token in [None, Some("a.b")] {
        assert_eq!(get(&app, WEEK, token).await.0, StatusCode::UNAUTHORIZED);
    }
    for uri in ["/api/me/home", "/api/me/home?week_start=x&week_end=y"] {
        assert_eq!(get(&app, uri, Some(TOKEN)).await.0, StatusCode::BAD_REQUEST);
    }
    assert!(log.lock().unwrap().is_empty(), "nada llega a Supabase");
    assert_eq!(
        get(&app, WEEK, Some("xxx.yyy.zzz")).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (app, _) = start(Mode::NoProfile).await;
    assert_eq!(get(&app, WEEK, Some(TOKEN)).await.0, StatusCode::NOT_FOUND);
    let (app, _) = start(Mode::AuthDown).await;
    assert_eq!(
        get(&app, WEEK, Some(TOKEN)).await.0,
        StatusCode::BAD_GATEWAY
    );
}
