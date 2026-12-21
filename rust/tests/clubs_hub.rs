//! «Mis clubes»: aislamiento por sesión, privacidad y tolerancia a fallos.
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
const USER_A: &str = "11111111-1111-4111-8111-111111111111";

#[derive(Clone, Debug)]
struct Call {
    method: String,
    path: String,
    query: String,
    auth: Option<String>,
    body: Value,
}

#[derive(Clone, Copy, Default)]
struct Faults {
    counts: bool,
    meetings: bool,
    signing: bool,
}

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
    server: tokio::task::JoinHandle<()>,
}

async fn start(faults: Faults) -> Harness {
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
            let auth = headers
                .get("authorization")
                .map(|v| v.to_str().unwrap().to_owned());
            let path = uri.path().to_owned();
            let query = q.unwrap_or_default();
            let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            log.lock().unwrap().push(Call {
                method: method.to_string(),
                path: path.clone(),
                query: query.clone(),
                auth: auth.clone(),
                body,
            });
            if auth.as_deref() != Some(&format!("Bearer {TOKEN_A}")) {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            let club = |id: i64, visibility: &str, banner: &str| {
                json!({
                    "id": id, "owner_id": if id == 1 { USER_A } else { "otra" }, "name": format!("Club {id}"),
                    "visibility": visibility, "current_book_id": "b1", "banner_url": banner, "icon_url": null,
                    "invite_code": format!("CODIGO{id}"), "next_meeting_at": "guardada",
                })
            };
            match path.as_str() {
                "/auth/v1/user" => Json(json!({"id": USER_A})).into_response(),
                "/rest/v1/profiles" => Json(json!([{"id": USER_A, "legacy_id": 7, "username": "", "avatar": "default.jpg"}])).into_response(),
                "/rest/v1/legacy_users" => Json(json!([{"legacy_id": 7, "username": "ana", "avatar": "fotos/ana.png"}])).into_response(),
                "/rest/v1/reading_club_members" => Json(json!([{"club_id": 1, "role": "owner", "status": "active"}])).into_response(),
                "/rest/v1/reading_clubs" if query.contains("visibility=eq.public") => Json(json!([
                    club(1, "public", "1/banner.png"),
                    club(2, "public", "https://otra.web/banner.png"),
                    club(3, "private", ""),
                ])).into_response(),
                "/rest/v1/reading_clubs" => Json(json!([club(1, "public", "1/banner.png")])).into_response(),
                "/rest/v1/books" => Json(json!([{"id": "b1", "title": "Libro"}])).into_response(),
                "/rest/v1/rpc/reading_club_member_counts" if faults.counts => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                "/rest/v1/rpc/reading_club_member_counts" => Json(json!([{"club_id": 1, "member_count": 4}, {"club_id": 2, "member_count": 9}])).into_response(),
                "/rest/v1/rpc/reading_club_next_meetings" if faults.meetings => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                "/rest/v1/rpc/reading_club_next_meetings" => Json(json!([{"club_id": 1, "next_meeting_at": "2026-12-30T19:00:00Z"}])).into_response(),
                p if p.starts_with("/storage/v1/object/sign/club-media/") && faults.signing => StatusCode::BAD_REQUEST.into_response(),
                "/storage/v1/object/sign/club-media/1/banner.png" => Json(json!({"signedURL": "/object/sign/club-media/1/banner.png?token=firma"})).into_response(),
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
    async fn get(&self, auth: Option<&str>) -> (StatusCode, Value) {
        let mut request = Request::builder().uri("/api/me/clubs");
        if let Some(auth) = auth {
            request = request.header("authorization", auth);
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
    fn calls(&self) -> Vec<Call> {
        self.log.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn hub_separates_my_clubs_from_discover_and_hides_invite_codes() {
    let h = start(Faults::default()).await;
    let (status, data) = h.get(Some(&format!("Bearer {TOKEN_A}"))).await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");

    assert_eq!(
        (
            data["profile"]["username"].clone(),
            data["profile"]["avatar"].clone()
        ),
        (json!("ana"), json!("fotos/ana.png"))
    );
    let mine = data["myClubs"].as_array().unwrap();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0]["id"], 1);
    assert_eq!(
        mine[0]["invite_code"], "CODIGO1",
        "en tu club se conserva el código"
    );
    assert_eq!(
        (
            mine[0]["is_member"].clone(),
            mine[0]["is_owner"].clone(),
            mine[0]["member_count"].clone()
        ),
        (json!(true), json!(true), json!(4))
    );
    assert_eq!(mine[0]["next_meeting_at"], "2026-12-30T19:00:00Z");
    assert_eq!(mine[0]["book"]["title"], "Libro");
    assert!(
        mine[0]["banner_asset_url"]
            .as_str()
            .unwrap()
            .ends_with("/storage/v1/object/sign/club-media/1/banner.png?token=firma")
    );

    let discover = data["discoverClubs"].as_array().unwrap();
    assert_eq!(
        discover.len(),
        1,
        "ni tus clubes ni los privados aparecen en Descubrir"
    );
    assert_eq!(discover[0]["id"], 2);
    assert!(
        discover[0].get("invite_code").is_none(),
        "Descubrir no expone códigos de invitación"
    );
    assert_eq!(discover[0]["member_count"], 9);
    assert_eq!(
        discover[0]["banner_asset_url"], "https://otra.web/banner.png",
        "una URL externa se deja igual"
    );
    assert!(!data.to_string().contains("CODIGO2") && !data.to_string().contains("CODIGO3"));

    let calls = h.calls();
    assert!(
        calls
            .iter()
            .all(|c| c.auth.as_deref() == Some(&format!("Bearer {TOKEN_A}"))),
        "todo va con la sesión"
    );
    let members = calls
        .iter()
        .find(|c| c.path == "/rest/v1/reading_club_members")
        .unwrap();
    assert!(
        members.query.contains(&format!("user_id=eq.{USER_A}"))
            && members.query.contains("status=eq.active")
    );
    let counts = calls
        .iter()
        .find(|c| c.path == "/rest/v1/rpc/reading_club_member_counts")
        .unwrap();
    assert_eq!(
        counts.body,
        json!({"p_club_ids": [1, 2]}),
        "el club privado se descarta antes de pedir nada más"
    );
    let sign = calls
        .iter()
        .find(|c| c.path.starts_with("/storage/"))
        .unwrap();
    assert_eq!(
        (sign.method.as_str(), sign.body.clone()),
        ("POST", json!({"expiresIn": 3600}))
    );
}

#[tokio::test]
async fn failed_meeting_refresh_and_signing_fall_back_like_the_web() {
    let h = start(Faults {
        meetings: true,
        signing: true,
        ..Faults::default()
    })
    .await;
    let (status, data) = h.get(Some(&format!("Bearer {TOKEN_A}"))).await;
    h.server.abort();
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["myClubs"][0]["next_meeting_at"], "guardada");
    assert!(
        data["myClubs"][0]["banner_asset_url"]
            .as_str()
            .unwrap()
            .ends_with("/storage/v1/object/public/club-media/1/banner.png")
    );
}

#[tokio::test]
async fn failed_member_counts_are_an_error_not_zeroes() {
    let h = start(Faults {
        counts: true,
        ..Faults::default()
    })
    .await;
    let (status, data) = h.get(Some(&format!("Bearer {TOKEN_A}"))).await;
    h.server.abort();
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(data["error"].is_string());
}

#[tokio::test]
async fn hub_requires_a_valid_session() {
    let h = start(Faults::default()).await;
    for auth in [None, Some("Bearer a.b"), Some("Basic x")] {
        let (status, _) = h.get(auth).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{auth:?}");
    }
    assert!(h.calls().is_empty());
    let (status, _) = h.get(Some("Bearer xxx.yyy.zzz")).await;
    h.server.abort();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
