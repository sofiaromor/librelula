//! Acciones en los clubes: validación, forma de las peticiones y errores.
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

type Call = (String, String, String, Value);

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

/// Supabase simulado: `answer` decide las respuestas que no son de sesión.
async fn start(answer: fn(&str, &str, &Value) -> Response) -> Harness {
    let log: Arc<Mutex<Vec<Call>>> = Arc::default();
    let seen = log.clone();
    let upstream = Router::new().fallback(
        move |method: Method, uri: Uri, RawQuery(q): RawQuery, headers: HeaderMap, body: String| {
            let seen = seen.clone();
            async move {
                assert_eq!(headers["apikey"], "sb_publishable_test");
                assert_eq!(headers["authorization"], format!("Bearer {TOKEN}"));
                match uri.path() {
                    "/auth/v1/user" => return Json(json!({"id": USER})).into_response(),
                    "/rest/v1/profiles" => return Json(json!([{"id": USER}])).into_response(),
                    _ => {}
                }
                let body = serde_json::from_str(&body).unwrap_or(Value::Null);
                let path = uri.path().replace("/rest/v1/", "");
                let reply = answer(method.as_str(), &path, &body);
                seen.lock()
                    .unwrap()
                    .push((method.to_string(), path, q.unwrap_or_default(), body));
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
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}

#[tokio::test]
async fn membership_progress_and_read_call_the_sql_functions() {
    let h = start(|_, path, _| match path {
        "rpc/join_reading_club_by_code" => Json(json!(7)).into_response(),
        "rpc/mark_reading_club_general_chat_read" => StatusCode::NO_CONTENT.into_response(),
        _ => Json(json!(true)).into_response(),
    })
    .await;
    let club = "/api/me/clubs/7";
    let ok = json!({"ok": true});
    let cases = [
        (
            "POST",
            "/api/me/clubs/join".to_owned(),
            json!({"invite_code": " ab12 "}),
            json!({"ok": true, "club_id": 7}),
            "join_reading_club_by_code",
            json!({"p_invite_code": "AB12"}),
        ),
        (
            "PUT",
            format!("{club}/membership"),
            json!({}),
            ok.clone(),
            "join_reading_club",
            json!({"p_club_id": 7, "p_invite_code": null}),
        ),
        (
            "DELETE",
            format!("{club}/membership"),
            Value::Null,
            ok.clone(),
            "leave_reading_club",
            json!({"p_club_id": 7}),
        ),
        (
            "PUT",
            format!("{club}/progress"),
            json!({"current_chapter": "0", "current_page": 41.9, "progress": 250}),
            ok.clone(),
            "update_reading_club_progress",
            json!({"p_club_id": 7, "p_current_chapter": 1, "p_current_page": 41, "p_progress": 100}),
        ),
        (
            "PUT",
            format!("{club}/read"),
            Value::Null,
            ok.clone(),
            "mark_reading_club_general_chat_read",
            json!({"p_club_id": 7}),
        ),
        (
            "PUT",
            "/api/me/club-posts/9/moderation".to_owned(),
            json!({"action": "safe"}),
            ok,
            "moderate_reading_club_post",
            json!({"p_post_id": 9, "p_action": "safe"}),
        ),
    ];
    for (method, uri, body, expected, name, sent) in cases {
        assert_eq!(
            h.call(method, &uri, body).await,
            (StatusCode::OK, expected),
            "{uri}"
        );
        assert_eq!(
            h.calls(),
            [("POST".into(), format!("rpc/{name}"), String::new(), sent)]
        );
    }
}

#[tokio::test]
async fn invalid_input_or_no_session_never_reaches_supabase() {
    let h = start(|_, _, _| Json(json!(true)).into_response()).await;
    let long = "a".repeat(2001);
    for (method, uri, body) in [
        ("POST", "/api/me/clubs/join", json!({"invite_code": "  "})),
        ("PUT", "/api/me/clubs/0/membership", json!({})),
        ("PUT", "/api/me/clubs/x/progress", json!({})),
        ("POST", "/api/me/clubs/7/posts", json!({"content": "  "})),
        ("POST", "/api/me/clubs/7/posts", json!({"content": long})),
        (
            "POST",
            "/api/me/clubs/7/posts",
            json!({"content": "a", "parent_post_id": "x"}),
        ),
        (
            "POST",
            "/api/me/clubs/7/posts",
            json!({"image_path": "otra/clubs/7/posts/a.png"}),
        ),
        (
            "POST",
            "/api/me/clubs/7/posts",
            json!({"image_path": format!("{USER}/clubs/7/posts/../a.png")}),
        ),
        (
            "PUT",
            "/api/me/club-posts/9/moderation",
            json!({"action": "otra"}),
        ),
        ("POST", "/api/me/club-posts/-1/reaction", json!({})),
    ] {
        assert_eq!(
            h.call(method, uri, body.clone()).await.0,
            StatusCode::BAD_REQUEST,
            "{uri} {body}"
        );
        assert_eq!(
            h.send(method, uri, body, false).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn only_known_database_messages_are_shown() {
    let h = start(|_, path, _| match path {
        "rpc/join_reading_club" => pg(400, "P0001", "El código de invitación no es válido."),
        "rpc/update_reading_club_progress" => pg(400, "P0001", "No perteneces a este club."),
        "rpc/moderate_reading_club_post" => pg(400, "P0001", "El mensaje no existe."),
        "rpc/mark_reading_club_general_chat_read" => pg(403, "42501", "permission denied"),
        _ => pg(400, "P0001", "secreto interno"),
    })
    .await;
    for (method, uri, body, status, text) in [
        (
            "PUT",
            "/api/me/clubs/7/membership",
            json!({}),
            400,
            "código de invitación",
        ),
        (
            "PUT",
            "/api/me/clubs/7/progress",
            json!({}),
            403,
            "No perteneces",
        ),
        (
            "PUT",
            "/api/me/club-posts/9/moderation",
            json!({"action": "delete"}),
            404,
            "no existe",
        ),
        (
            "PUT",
            "/api/me/clubs/7/read",
            json!({}),
            403,
            "No tienes permiso",
        ),
        (
            "DELETE",
            "/api/me/clubs/7/membership",
            json!({}),
            502,
            "No se pudo",
        ),
    ] {
        let (code, body) = h.call(method, uri, body).await;
        let message = body["error"].as_str().unwrap();
        assert_eq!(code.as_u16(), status, "{uri}");
        assert!(message.contains(text), "{message}");
        assert!(!body.to_string().contains("interno"));
    }
}

#[tokio::test]
async fn posts_are_signed_by_the_session_and_replies_stay_in_their_conversation() {
    let h = start(|method, _, _| match method {
        "GET" => Json(json!([{"id": 5, "club_id": 7, "channel": "chapter", "chapter_number": 2}]))
            .into_response(),
        _ => (StatusCode::CREATED, Json(json!([{"id": 88}]))).into_response(),
    })
    .await;
    let image = format!("{USER}/clubs/7/posts/1-a.png");
    let mut post = json!({"channel": "chapter", "chapter_number": 2, "parent_post_id": 5,
        "content": " Hola ", "image_path": image, "contains_spoilers": true, "user_id": "otra"});
    let uri = "/api/me/clubs/7/posts";
    assert_eq!(
        h.call("POST", uri, post.clone()).await,
        (StatusCode::OK, json!({"ok": true, "id": 88}))
    );
    let calls = h.calls();
    assert!(calls[0].2.contains("id=eq.5"));
    assert_eq!(
        calls[1].3,
        json!({"club_id": 7, "user_id": USER, "channel": "chapter", "chapter_number": 2,
            "parent_post_id": 5, "content": "Hola", "quote_text": "", "image_path": image,
            "contains_spoilers": true})
    );
    // El mismo mensaje como respuesta en otro capítulo se rechaza sin insertar.
    post["chapter_number"] = json!(3);
    assert_eq!(h.call("POST", uri, post).await.0, StatusCode::BAD_REQUEST);
    assert!(h.calls().iter().all(|call| call.0 == "GET"));
}

#[tokio::test]
async fn locked_chapters_reject_the_post_with_a_clear_message() {
    let h = start(|_, _, _| pg(403, "42501", "new row violates row-level security")).await;
    let (status, body) = h
        .call("POST", "/api/me/clubs/7/posts", json!({"content": "a"}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "No puedes escribir en esta conversación.");
}

#[tokio::test]
async fn reactions_toggle_only_my_own_row() {
    let uri = "/api/me/club-posts/9/reaction";
    let on = start(|method, _, _| match method {
        "DELETE" => Json(json!([])).into_response(),
        _ => (StatusCode::CREATED, Json(json!([{"post_id": 9}]))).into_response(),
    })
    .await;
    let (_, body) = on.call("POST", uri, json!({"reaction": "leaf"})).await;
    assert_eq!(body["active"], true);
    let calls = on.calls();
    for part in [
        "post_id=eq.9",
        &format!("user_id=eq.{USER}"),
        "reaction=eq.leaf",
    ] {
        assert!(calls[0].2.contains(part), "{}", calls[0].2);
    }
    assert_eq!(
        calls[1].3,
        json!({"post_id": 9, "user_id": USER, "reaction": "leaf"})
    );

    let off = start(|_, _, _| Json(json!([{"post_id": 9}])).into_response()).await;
    let (_, body) = off.call("POST", uri, json!({})).await;
    assert_eq!(body["active"], false);
    assert_eq!(off.calls().len(), 1);

    let twice = start(|method, _, _| match method {
        "DELETE" => Json(json!([])).into_response(),
        _ => pg(409, "23505", "duplicate key"),
    })
    .await;
    assert_eq!(twice.call("POST", uri, json!({})).await.1["active"], true);

    let gone = start(|method, _, _| match method {
        "DELETE" => Json(json!([])).into_response(),
        _ => pg(409, "23503", "foreign key"),
    })
    .await;
    assert_eq!(
        gone.call("POST", uri, json!({})).await.0,
        StatusCode::NOT_FOUND
    );
}
