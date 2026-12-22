//! Amigos y notificaciones: validación, dueño de las escrituras y errores.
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
const THIRD: &str = "33333333-3333-4333-8333-333333333333";

/// Método, tabla, consulta decodificada, cabecera `Prefer` y cuerpo.
type Call = (String, String, String, String, Value);
type Answer = fn(&str, &str, &str) -> Response;

struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
}

fn decode(query: &str) -> String {
    let bytes = query.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&query[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

// El arnés común intercepta `profiles`, que aquí es parte de lo que se prueba.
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
                    return Json(json!({"id": ME})).into_response();
                }
                let path = uri.path().replace("/rest/v1/", "");
                let query = decode(&q.unwrap_or_default());
                if path == "profiles" && query.contains("is_admin") {
                    return Json(json!([{"id": ME}])).into_response();
                }
                let prefer = headers
                    .get("prefer")
                    .map(|v| v.to_str().unwrap().to_owned())
                    .unwrap_or_default();
                let reply = answer(method.as_str(), &path, &query);
                let body = serde_json::from_str(&body).unwrap_or(Value::Null);
                seen.lock()
                    .unwrap()
                    .push((method.to_string(), path, query, prefer, body));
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
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }
    async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.send("GET", uri, Value::Null, true).await
    }
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}

fn pg(status: u16, code: &str, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"code": code, "message": message, "details": "detalle interno"})),
    )
        .into_response()
}

fn data(method: &str, path: &str, query: &str) -> Response {
    match (method, path) {
        ("GET", "profiles") if query.contains("friend_code=eq.") => {
            Json(json!([{"id": OTHER, "username": "otra"}])).into_response()
        }
        ("GET", "profiles") if query.contains("id=in.") => Json(json!([
            {"id": THIRD, "username": "tercera"}, {"id": OTHER, "username": "otra"},
        ]))
        .into_response(),
        ("GET", "profiles") => Json(json!([{"id": ME, "username": "yo"}])).into_response(),
        ("GET", "user_follows") => Json(json!([
            {"following_id": OTHER, "created_at": "2026-02-02"},
            {"following_id": THIRD, "created_at": "2026-01-01"},
        ]))
        .into_response(),
        ("DELETE", "user_follows") => Json(json!([])).into_response(),
        ("POST", "user_follows") => StatusCode::CREATED.into_response(),
        ("POST", "rpc/profile_social_connections") => Json(json!([{"id": OTHER}])).into_response(),
        ("GET", "notifications") => Json(json!([
            {"id": "n1", "recipient_id": ME}, {"id": "n2", "recipient_id": OTHER},
        ]))
        .into_response(),
        ("HEAD", "notifications") => ([("content-range", "0-6/7")], "").into_response(),
        ("PATCH", "notifications") => StatusCode::NO_CONTENT.into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[tokio::test]
async fn every_route_needs_a_session() {
    let h = start(data).await;
    let follow = format!("/api/me/social/following/{OTHER}");
    let connections = format!("/api/me/social/connections/{OTHER}");
    for (method, uri) in [
        ("GET", "/api/me/social/profile"),
        ("GET", "/api/me/social/search?code=AB"),
        ("GET", "/api/me/social/following"),
        ("PUT", follow.as_str()),
        ("DELETE", follow.as_str()),
        ("GET", connections.as_str()),
        ("GET", "/api/me/social/notifications"),
        ("PUT", "/api/me/social/notifications/read"),
    ] {
        let (status, _) = h.send(method, uri, json!({"ids": []}), false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn invalid_input_never_reaches_supabase() {
    let h = start(data).await;
    for (method, uri, body) in [
        ("GET", "/api/me/social/search?code=%20%21", Value::Null),
        ("PUT", "/api/me/social/following/abc", Value::Null),
        ("DELETE", "/api/me/social/following/abc", Value::Null),
        ("GET", "/api/me/social/connections/abc", Value::Null),
        ("PUT", "/api/me/social/notifications/read", json!({})),
        (
            "PUT",
            "/api/me/social/notifications/read",
            json!({"ids": [""]}),
        ),
        (
            "PUT",
            "/api/me/social/notifications/read",
            json!({"ids": ["x),recipient_id.neq.(1"]}),
        ),
    ] {
        let (status, _) = h.send(method, uri, body, true).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    let long = format!("/api/me/social/search?code={}", "A".repeat(65));
    assert_eq!(h.get(&long).await.1["profile"], Value::Null);
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn profile_search_and_following_join_the_rows() {
    let h = start(data).await;
    let (status, body) = h.get("/api/me/social/profile").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["profile"]["username"], "yo");
    let calls = h.calls();
    assert_eq!(
        calls[0].2,
        format!("select=id,username,display_name,friend_code,avatar,bio&id=eq.{ME}")
    );

    let (_, body) = h.get("/api/me/social/search?code=%20lib-ab%2012%20").await;
    assert_eq!(body["profile"]["is_self"], false);
    // Dos filas de seguimiento no son un `maybeSingle` válido.
    assert_eq!(body["profile"]["is_following"], false);
    let calls = h.calls();
    assert!(calls[0].2.ends_with("friend_code=eq.LIB-AB12"));
    assert_eq!(
        calls[1].2,
        format!("select=following_id&follower_id=eq.{ME}&following_id=eq.{OTHER}")
    );

    let (_, body) = h.get("/api/me/social/following").await;
    assert_eq!(body["items"][0]["id"], OTHER);
    assert_eq!(body["items"][0]["followed_at"], "2026-02-02");
    assert_eq!(body["items"][1]["username"], "tercera");
    let calls = h.calls();
    assert_eq!(
        calls[0].2,
        format!("select=following_id,created_at&follower_id=eq.{ME}&order=created_at.desc")
    );
    assert!(
        calls[1]
            .2
            .contains(&format!(r#"id=in.("{OTHER}","{THIRD}")"#))
    );
}

#[tokio::test]
async fn follow_writes_are_limited_to_the_owner() {
    let h = start(data).await;
    let uri = format!("/api/me/social/following/{OTHER}");
    let body = json!({"follower_id": THIRD});
    assert_eq!(h.send("PUT", &uri, body, true).await.0, StatusCode::OK);
    let calls = h.calls();
    assert_eq!(calls[0].2, "on_conflict=follower_id,following_id");
    assert_eq!(calls[0].3, "resolution=merge-duplicates,return=minimal");
    assert_eq!(
        calls[0].4,
        json!({"follower_id": ME, "following_id": OTHER})
    );

    let own = format!("/api/me/social/following/{ME}");
    let (status, body) = h.send("PUT", &own, Value::Null, true).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "No puedes seguirte a ti misma.");
    assert!(h.calls().is_empty());

    assert_eq!(
        h.send("DELETE", &uri, Value::Null, true).await.0,
        StatusCode::OK
    );
    let calls = h.calls();
    assert_eq!(
        calls[0].2,
        format!("follower_id=eq.{ME}&following_id=eq.{OTHER}")
    );

    let uri = format!("/api/me/social/connections/{OTHER}?direction=todo");
    assert_eq!(h.get(&uri).await.1["items"][0]["id"], OTHER);
    assert_eq!(
        h.calls()[0].4,
        json!({"p_profile_id": OTHER, "p_direction": "followers"})
    );
}

#[tokio::test]
async fn notifications_are_listed_counted_and_marked_only_for_me() {
    let h = start(data).await;
    let (status, body) = h.get("/api/me/social/notifications?limit=500").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["available"], true);
    assert_eq!(body["unreadCount"], 7);
    assert_eq!(
        body["notifications"],
        json!([{"id": "n1", "recipient_id": ME}])
    );
    let calls = h.calls();
    let list = calls.iter().find(|c| c.0 == "GET").unwrap();
    assert!(list.2.ends_with(&format!(
        "recipient_id=eq.{ME}&order=created_at.desc&limit=40"
    )));
    let count = calls.iter().find(|c| c.0 == "HEAD").unwrap();
    assert_eq!(
        count.2,
        format!("select=id&recipient_id=eq.{ME}&read_at=is.null")
    );
    assert_eq!(count.3, "count=exact");

    let read = "/api/me/social/notifications/read";
    let (_, body) = h
        .send("PUT", read, json!({"ids": [OTHER, OTHER]}), true)
        .await;
    assert_eq!(body["count"], 1);
    let calls = h.calls();
    assert_eq!(
        calls[0].2,
        format!(r#"recipient_id=eq.{ME}&read_at=is.null&id=in.("{OTHER}")"#)
    );
    assert!(calls[0].4["read_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(calls[0].4.as_object().unwrap().len(), 1);

    h.send("PUT", read, json!({"ids": []}), true).await;
    assert_eq!(
        h.calls()[0].2,
        format!("recipient_id=eq.{ME}&read_at=is.null")
    );
}

#[tokio::test]
async fn a_missing_notifications_table_is_not_an_error() {
    let h = start(|method, _, _| match method {
        "HEAD" => StatusCode::NOT_FOUND.into_response(),
        _ => pg(
            404,
            "PGRST205",
            "Could not find the table 'public.notifications' in the schema cache",
        ),
    })
    .await;
    let (status, body) = h.get("/api/me/social/notifications").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["available"], false);
    assert_eq!(body["notifications"], json!([]));
    let (status, body) = h
        .send(
            "PUT",
            "/api/me/social/notifications/read",
            json!({"ids": []}),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (&body["available"], &body["count"]),
        (&json!(false), &json!(0))
    );
}

#[tokio::test]
async fn supabase_errors_keep_the_web_messages_without_details() {
    let h = start(|_, _, _| pg(500, "XX000", "secreto de la base")).await;
    let follow = format!("/api/me/social/following/{OTHER}");
    let connections = format!("/api/me/social/connections/{OTHER}");
    for (method, uri, message) in [
        (
            "GET",
            "/api/me/social/profile",
            "No se pudo cargar tu perfil social.",
        ),
        (
            "GET",
            "/api/me/social/search?code=AB",
            "No se pudo buscar ese código.",
        ),
        (
            "GET",
            "/api/me/social/following",
            "No se pudieron cargar tus amigos.",
        ),
        ("PUT", follow.as_str(), "No se pudo añadir a esta persona."),
        ("DELETE", follow.as_str(), "No se pudo dejar de seguir."),
        (
            "GET",
            connections.as_str(),
            "No se pudieron cargar las conexiones.",
        ),
        (
            "GET",
            "/api/me/social/notifications",
            "No se pudieron cargar las notificaciones.",
        ),
        (
            "PUT",
            "/api/me/social/notifications/read",
            "No se pudieron marcar las notificaciones.",
        ),
    ] {
        let (status, body) = h.send(method, uri, json!({"ids": []}), true).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{method} {uri}");
        assert_eq!(body, json!({"error": message}), "{method} {uri}");
    }
}
