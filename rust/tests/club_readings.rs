//! Crear clubes y cambiar su lectura.
use axum::{Json, http::StatusCode, response::IntoResponse};
use serde_json::{Value, json};

mod common;
use common::{USER, pg, start};

fn new_club() -> Value {
    json!({"name": " Mesa ", "visibility": "private", "book_id": "libro-1", "chapter_count": "2",
        "next_meeting_at": "2027-01-01T10:00:00.000Z", "owner_id": "otra"})
}

#[tokio::test]
async fn a_new_club_belongs_to_the_session_and_gets_chapters_and_first_meeting() {
    let h = start(|_, path, _| match path {
        "reading_clubs" => Json(json!([{"id": 7, "name": "Mesa"}])).into_response(),
        // La primera reunión es opcional: su fallo no deshace el club.
        "reading_club_meetings" => pg(500, "XX000", "fallo"),
        _ => Json(json!(true)).into_response(),
    })
    .await;
    let (status, body) = h.call("POST", "/api/me/clubs", new_club()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["club"], json!({"id": 7, "name": "Mesa"}));
    let calls = h.calls();
    assert_eq!(
        calls[0].3,
        json!({"owner_id": USER, "name": "Mesa", "description": "", "visibility": "private",
            "current_book_id": "libro-1", "next_meeting_at": "2027-01-01T10:00:00.000Z"})
    );
    assert_eq!(
        calls[1].3,
        json!({"p_club_id": 7, "p_chapters": [{"title": "Capítulo 1", "end_page": null},
            {"title": "Capítulo 2", "end_page": null}]})
    );
    assert_eq!(
        (
            calls[2].3["club_id"].clone(),
            calls[2].3["created_by"].clone()
        ),
        (json!(7), json!(USER))
    );
    assert_eq!(calls.len(), 3);
}

#[tokio::test]
async fn a_half_created_club_is_removed() {
    let h = start(|_, path, _| match path {
        "reading_clubs" => Json(json!([{"id": 7}])).into_response(),
        _ => pg(500, "XX000", "fallo interno"),
    })
    .await;
    let (status, _) = h.call("POST", "/api/me/clubs", new_club()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let calls = h.calls();
    let last = calls.last().unwrap();
    assert_eq!(
        (last.0.as_str(), last.1.as_str()),
        ("DELETE", "reading_clubs")
    );
    assert!(last.2.contains("id=eq.7") && last.2.contains(&format!("owner_id=eq.{USER}")));
}

#[tokio::test]
async fn readings_start_and_finish_through_the_sql_functions() {
    let h = start(|_, _, _| Json(json!(31)).into_response()).await;
    let uri = "/api/me/clubs/7/start-reading";
    let (_, body) = h
        .call("POST", uri, json!({"book_id": "b", "chapter_count": 999}))
        .await;
    assert_eq!(body["reading_id"], 31);
    let (_, name, _, sent) = h.calls().remove(0);
    assert_eq!(name, "rpc/start_reading_club_book");
    assert_eq!(sent["p_chapters"].as_array().unwrap().len(), 160);

    let uri = "/api/me/clubs/7/finish-reading";
    assert_eq!(h.call("POST", uri, json!({})).await.0, StatusCode::OK);
    assert_eq!(
        h.calls()[0].3,
        json!({"p_club_id": 7, "p_next_book_id": null, "p_next_chapters": []})
    );
    h.call(
        "POST",
        uri,
        json!({"next_book_id": "c", "chapter_count": ""}),
    )
    .await;
    let sent = h.calls().remove(0).3;
    assert_eq!(sent["p_next_book_id"], "c");
    assert_eq!(sent["p_next_chapters"].as_array().unwrap().len(), 10);
}

#[tokio::test]
async fn invalid_input_and_known_errors_are_explained() {
    let h = start(|_, path, _| match path {
        "reading_clubs" => pg(409, "23503", "foreign key"),
        _ => pg(400, "P0001", "El club ya tiene una lectura activa."),
    })
    .await;
    for (key, value) in [
        ("name", json!("ab")),
        ("visibility", json!("otra")),
        ("book_id", json!("")),
        ("next_meeting_at", json!("mañana")),
    ] {
        let mut body = new_club();
        body[key] = value;
        let (status, _) = h.call("POST", "/api/me/clubs", body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{key}");
        let (status, _) = h.send("POST", "/api/me/clubs", body, false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let uri = "/api/me/clubs/7/start-reading";
    assert_eq!(
        h.call("POST", uri, json!({})).await.0,
        StatusCode::BAD_REQUEST
    );
    assert!(h.calls().is_empty());

    let (status, body) = h.call("POST", uri, json!({"book_id": "b"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "El club ya tiene una lectura activa.");
    let (status, body) = h.call("POST", "/api/me/clubs", new_club()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "Elige un libro válido del catálogo.");
}
