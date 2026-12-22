//! Colecciones con Supabase simulado.

mod common;

use axum::{
    Json, Router,
    body::Body,
    extract::RawQuery,
    http::{HeaderMap, Request, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use common::{USER, pg, start};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const ID: &str = "22222222-2222-4222-8222-222222222222";
const OTHER: &str = "33333333-3333-4333-8333-333333333333";

fn ok(body: Value) -> Response {
    Json(body).into_response()
}

fn data(method: &str, path: &str, _: &Value) -> Response {
    match (method, path) {
        ("GET", "reader_collections") => ok(json!([{"id": ID, "title": "T"}])),
        ("POST", "reader_collections") => ok(json!([{"id": ID, "title": "Nueva"}])),
        ("GET", "reader_collection_books") => ok(
            json!([{"collection_id": ID, "book_id": "b,2"}, {"collection_id": ID, "book_id": "b1"}]),
        ),
        ("GET", "reader_collection_likes") => ok(json!([{"collection_id": ID, "user_id": USER}])),
        ("GET", "books") => {
            ok(json!([{"id": "b1", "title": "Uno"}, {"id": "b,2", "title": "Dos"}]))
        }
        ("GET", "library_collections") => ok(json!([{"id": ID, "owner_id": OTHER}])),
        ("GET", "library_collection_books") => ok(json!([{
            "collection_id": ID, "book_id": "b1", "sort_order": 0, "added_at": "x",
            "books": {"id": "b1", "title": "Uno"}
        }])),
        ("GET", "library_collection_follows") => ok(json!([{"collection_id": ID}])),
        ("POST", "rpc/get_library_collection_follower_counts") => {
            ok(json!([{"collection_id": ID, "follower_count": 3}]))
        }
        ("POST" | "PATCH", "library_collections") => ok(json!([{"id": ID}])),
        _ => ok(json!([])),
    }
}

#[tokio::test]
async fn writes_without_session_are_401_and_invalid_input_never_reaches_supabase() {
    let supabase = start(data).await;
    let writes = [
        ("POST", "/api/collections/reader".to_owned()),
        ("PUT", format!("/api/collections/{ID}/like")),
        ("DELETE", format!("/api/collections/{ID}/like")),
        ("POST", "/api/collections/library".to_owned()),
        ("PUT", format!("/api/collections/library/{ID}")),
        ("DELETE", format!("/api/collections/library/{ID}")),
        ("PUT", format!("/api/collections/library/{ID}/follow")),
        ("DELETE", format!("/api/collections/library/{ID}/follow")),
    ];
    for (method, uri) in writes {
        let (status, _) = supabase.send(method, &uri, json!({}), false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    let invalid = [
        ("GET", "/api/collections/public?creator_id=x", json!({})),
        ("POST", "/api/collections/reader", json!({"title": "ab"})),
        ("PUT", "/api/collections/x/like", json!({})),
        ("GET", "/api/collections/library/profile/x", json!({})),
        ("POST", "/api/collections/library", json!({"name": "  "})),
        ("DELETE", "/api/collections/library/x", json!({})),
        ("PUT", "/api/collections/library/x/follow", json!({})),
    ];
    for (method, uri, body) in invalid {
        let (status, _) = supabase.call(method, uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    assert!(supabase.calls().is_empty());
}

#[tokio::test]
async fn public_list_is_assembled_and_only_public() {
    let supabase = start(data).await;
    let (status, body) = supabase
        .call("GET", "/api/collections/public?limit=99", json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let item = &body["collections"][0];
    assert_eq!(item["books"][0]["title"], "Dos");
    assert_eq!(item["books"][1]["title"], "Uno");
    assert_eq!(item["likes"], 1);
    assert_eq!(item["liked"], true);
    let calls = supabase.calls();
    assert!(calls[0].2.contains("is_public=eq.true"));
    assert!(calls[0].2.contains("limit=30"));
    // El id de libro con coma viaja entrecomillado.
    let books = calls.iter().find(|c| c.1 == "books").unwrap();
    assert!(books.2.contains("%22b%2C2%22"), "{}", books.2);
}

#[tokio::test]
async fn visitors_read_without_token() {
    let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let log = seen.clone();
    let upstream = Router::new().fallback(
        move |uri: Uri, RawQuery(query): RawQuery, headers: HeaderMap| {
            let log = log.clone();
            async move {
                assert!(!headers.contains_key("authorization"));
                let path = uri.path().replace("/rest/v1/", "");
                log.lock()
                    .unwrap()
                    .push((path.clone(), query.unwrap_or_default()));
                data("GET", &path, &Value::Null)
            }
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client =
        librelula_web::CatalogClient::new(&format!("http://{address}"), "sb_publishable_test")
            .unwrap();
    let app = librelula_web::app_with_catalog(client);
    for uri in [
        "/api/collections/public".to_owned(),
        format!("/api/collections/library/profile/{OTHER}"),
    ] {
        let request = Request::builder().uri(&uri).body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["ok"], true);
    }
    let calls = seen.lock().unwrap();
    assert!(calls.iter().all(|c| c.0 != "library_collection_follows"));
    let library = calls.iter().find(|c| c.0 == "library_collections").unwrap();
    assert!(library.1.contains("visibility=eq.public"));
}

#[tokio::test]
async fn library_of_another_person_shows_only_public_with_counts() {
    let supabase = start(data).await;
    let uri = format!("/api/collections/library/profile/{OTHER}");
    let (status, body) = supabase.call("GET", &uri, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["available"], true);
    assert_eq!(body["viewerId"], USER);
    let item = &body["collections"][0];
    assert_eq!(item["books"][0]["title"], "Uno");
    assert_eq!(item["books"][0]["added_at"], "x");
    assert_eq!(item["follower_count"], 3);
    assert_eq!(item["followed_by_viewer"], true);
    assert_eq!(item["is_owner"], false);
    let calls = supabase.calls();
    assert!(calls[0].2.contains("visibility=eq.public"));
    let follows = calls
        .iter()
        .find(|c| c.1 == "library_collection_follows")
        .unwrap();
    assert!(follows.2.contains(&format!("user_id=eq.{USER}")));
}

#[tokio::test]
async fn writes_are_limited_to_the_owner() {
    let supabase = start(data).await;
    let like = format!("/api/collections/{ID}/like");
    let item = format!("/api/collections/library/{ID}");
    let follow = format!("{item}/follow");
    for (method, uri) in [("DELETE", &like), ("DELETE", &item), ("DELETE", &follow)] {
        let (status, _) = supabase.call(method, uri, json!({})).await;
        assert_eq!(status, StatusCode::OK);
        let calls = supabase.calls();
        let owner = if uri == &item { "owner_id" } else { "user_id" };
        assert!(calls[0].2.contains(&format!("{owner}=eq.{USER}")), "{uri}");
    }
    // La identidad del cuerpo se ignora.
    let body = json!({"name": "N", "owner_id": OTHER, "accent_color": "#000000", "book_ids": ["b1", "b1"]});
    let (status, reply) = supabase.call("PUT", &item, body.clone()).await;
    assert_eq!((status, &reply["id"]), (StatusCode::OK, &json!(ID)));
    let calls = supabase.calls();
    assert!(calls[0].2.contains(&format!("owner_id=eq.{USER}")));
    assert_eq!(calls[0].3["accent_color"], "#b8896a");
    assert_eq!(calls[0].3["visibility"], "private");
    assert_eq!(calls[0].3.get("owner_id"), None);
    assert_eq!(calls[1].3["target_book_ids"], json!(["b1"]));
    let (status, _) = supabase
        .call("POST", "/api/collections/library", body)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(supabase.calls()[0].3["owner_id"], USER);
    let body = json!({"title": "Nueva", "creator_id": OTHER, "book_ids": ["b1"]});
    let (status, reply) = supabase.call("POST", "/api/collections/reader", body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["collection"]["likes"], 1);
    let calls = supabase.calls();
    assert_eq!(calls[0].3["creator_id"], USER);
    assert_eq!(calls[1].3[0]["sort_order"], 0);
}

fn broken_books(method: &str, path: &str, body: &Value) -> Response {
    match (method, path) {
        ("POST", "rpc/set_library_collection_books") => {
            pg(400, "P0001", "book is not in owner library")
        }
        ("POST", "reader_collection_books") => pg(409, "23503", "secreto interno"),
        _ => data(method, path, body),
    }
}

#[tokio::test]
async fn failed_books_undo_the_new_library_collection_only() {
    let supabase = start(broken_books).await;
    let body = json!({"name": "N", "book_ids": ["b1"]});
    let (status, reply) = supabase
        .call("POST", "/api/collections/library", body.clone())
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(reply["error"], "book is not in owner library");
    let calls = supabase.calls();
    let undo = calls.last().unwrap();
    assert_eq!(
        (undo.0.as_str(), undo.1.as_str()),
        ("DELETE", "library_collections")
    );
    assert!(undo.2.contains(&format!("owner_id=eq.{USER}")));
    let uri = format!("/api/collections/library/{ID}");
    supabase.call("PUT", &uri, body).await;
    assert!(supabase.calls().iter().all(|c| c.0 != "DELETE"));
    // En las colecciones de lectoras, como antes, no se borra nada.
    let body = json!({"title": "Nueva", "book_ids": ["b1"]});
    let (status, reply) = supabase.call("POST", "/api/collections/reader", body).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(reply, json!({"error": "No se pudieron añadir los libros."}));
    assert!(supabase.calls().iter().all(|c| c.0 != "DELETE"));
}

fn no_schema(_: &str, _: &str, _: &Value) -> Response {
    pg(404, "PGRST205", "secreto interno")
}

#[tokio::test]
async fn missing_schema_is_flagged_without_details() {
    let supabase = start(no_schema).await;
    let item = format!("/api/collections/library/{ID}");
    let follow = format!("{item}/follow");
    let profile = format!("/api/collections/library/profile/{USER}");
    for (method, uri) in [
        ("GET", profile.as_str()),
        ("POST", "/api/collections/library"),
        ("DELETE", item.as_str()),
        ("PUT", follow.as_str()),
    ] {
        let (status, body) = supabase.call(method, uri, json!({"name": "N"})).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(body["unavailable"], true);
        assert!(!body.to_string().contains("secreto"));
    }
}

fn broken(_: &str, _: &str, _: &Value) -> Response {
    pg(500, "XX000", "secreto interno")
}

fn duplicated(_: &str, _: &str, _: &Value) -> Response {
    pg(409, "23505", "secreto interno")
}

#[tokio::test]
async fn supabase_errors_use_own_messages() {
    let supabase = start(broken).await;
    let like = format!("/api/collections/{ID}/like");
    let item = format!("/api/collections/library/{ID}");
    let follow = format!("{item}/follow");
    let profile = format!("/api/collections/library/profile/{USER}");
    for (method, uri, message) in [
        (
            "GET",
            "/api/collections/public",
            "No se pudieron cargar las colecciones.",
        ),
        (
            "GET",
            profile.as_str(),
            "No se pudieron cargar las colecciones.",
        ),
        ("PUT", like.as_str(), "No se pudo actualizar el me gusta."),
        (
            "POST",
            "/api/collections/reader",
            "No se pudo crear la colección.",
        ),
        (
            "POST",
            "/api/collections/library",
            "No se pudo guardar la colección.",
        ),
        ("DELETE", item.as_str(), "No se pudo eliminar la colección."),
        ("PUT", follow.as_str(), "No se pudo seguir la colección."),
        (
            "DELETE",
            follow.as_str(),
            "No se pudo dejar de seguir la colección.",
        ),
    ] {
        let body = json!({"name": "N", "title": "Nueva"});
        let (_, reply) = supabase.call(method, uri, body).await;
        assert_eq!(reply["error"], message, "{method} {uri}");
    }
    let supabase = start(duplicated).await;
    let (status, reply) = supabase
        .call("POST", "/api/collections/library", json!({"name": "N"}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(reply["error"], "Ya tienes una colección con ese nombre.");
}
