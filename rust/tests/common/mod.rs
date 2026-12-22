//! Supabase simulado y cliente de pruebas para las escrituras de clubes.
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
pub const USER: &str = "11111111-1111-4111-8111-111111111111";

pub type Call = (String, String, String, Value);

pub struct Harness {
    app: Router,
    log: Arc<Mutex<Vec<Call>>>,
}

pub fn pg(status: u16, code: &str, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"code": code, "message": message, "details": "detalle interno"})),
    )
        .into_response()
}

/// Supabase simulado: `answer` decide las respuestas que no son de sesión.
pub async fn start(answer: fn(&str, &str, &Value) -> Response) -> Harness {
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
    pub async fn call(&self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        self.send(method, uri, body, true).await
    }
    pub async fn send(
        &self,
        method: &str,
        uri: &str,
        body: Value,
        auth: bool,
    ) -> (StatusCode, Value) {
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
    pub fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.log.lock().unwrap())
    }
}
