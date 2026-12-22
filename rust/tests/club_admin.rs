//! Gestión de clubes: validación, forma de las peticiones y permisos.
use axum::{Json, http::StatusCode, response::IntoResponse};
use serde_json::{Value, json};

mod common;
use common::{USER, pg, start};

const OTHER: &str = "22222222-2222-4222-8222-222222222222";

#[tokio::test]
async fn management_calls_the_sql_functions_with_clean_values() {
    let h = start(|_, path, _| match path {
        "rpc/award_reading_club_bookmark" => Json(json!(12)).into_response(),
        _ => Json(json!(true)).into_response(),
    })
    .await;
    let person = format!("/api/me/clubs/7/members/{OTHER}");
    let cases = [
        (
            "PUT",
            person.as_str(),
            json!({"role": "moderator"}),
            "set_reading_club_member_role",
            json!({"p_club_id": 7, "p_user_id": OTHER, "p_role": "moderator"}),
        ),
        (
            "DELETE",
            person.as_str(),
            Value::Null,
            "remove_reading_club_member",
            json!({"p_club_id": 7, "p_user_id": OTHER}),
        ),
        (
            "DELETE",
            "/api/me/clubs/7",
            Value::Null,
            "delete_reading_club",
            json!({"p_club_id": 7}),
        ),
        (
            "PUT",
            "/api/me/clubs/7/settings",
            json!({"name": " Club ", "visibility": "private", "icon_url": "a/b.png", "rules": [" Uno ", "", 3]}),
            "update_reading_club_settings",
            json!({"p_club_id": 7, "p_name": "Club", "p_description": "", "p_visibility": "private",
                "p_banner_url": "", "p_icon_url": "a/b.png", "p_rules": ["Uno"]}),
        ),
        (
            "PUT",
            "/api/me/clubs/7/chapters",
            json!({"chapters": [{"title": "", "end_page": 10}, {"title": "Dos"}, {"title": "Tres", "end_page": 11}]}),
            "replace_reading_club_chapters",
            json!({"p_club_id": 7, "p_chapters": [{"title": "Capítulo 1", "end_page": 10},
                {"title": "Dos", "end_page": null}, {"title": "Tres", "end_page": 11}]}),
        ),
        (
            "PUT",
            "/api/me/clubs/7/plan",
            json!({"enabled": true, "unlocked_chapter": "3", "next_unlock_at": "2027-01-01T10:00:00.000Z",
                "interval_days": "", "chapters_per_period": 0}),
            "update_reading_club_plan",
            json!({"p_club_id": 7, "p_enabled": true, "p_unlocked_chapter": 3,
                "p_next_unlock_at": "2027-01-01T10:00:00.000Z", "p_interval_days": 7, "p_chapters_per_period": 1}),
        ),
        (
            "POST",
            "/api/me/clubs/7/bookmarks",
            json!({"user_id": OTHER, "label": " Constancia "}),
            "award_reading_club_bookmark",
            json!({"p_club_id": 7, "p_user_id": OTHER, "p_label": "Constancia", "p_description": ""}),
        ),
        (
            "DELETE",
            "/api/me/club-bookmarks/12",
            Value::Null,
            "revoke_reading_club_bookmark",
            json!({"p_achievement_id": 12}),
        ),
    ];
    for (method, uri, body, name, sent) in cases {
        let (status, reply) = h.call(method, uri, body).await;
        assert_eq!(status, StatusCode::OK, "{method} {uri}");
        assert_eq!(reply["ok"], true);
        assert_eq!(
            h.calls(),
            [("POST".into(), format!("rpc/{name}"), String::new(), sent)]
        );
    }
}

#[tokio::test]
async fn meetings_are_created_by_the_session_and_edited_by_id() {
    let h = start(|_, _, _| Json(json!([{"id": 3}])).into_response()).await;
    let body = json!({"title": "", "starts_at": "2027-01-01T10:00:00Z", "ends_at": "",
        "event_type": "fiesta", "created_by": OTHER, "club_id": 99});
    let (status, reply) = h
        .call("POST", "/api/me/clubs/7/meetings", body.clone())
        .await;
    assert_eq!((status, &reply["id"]), (StatusCode::OK, &json!(3)));
    let values = json!({"title": "Reunión del club", "starts_at": "2027-01-01T10:00:00Z", "ends_at": null,
        "location": "", "description": "", "event_type": "meeting"});
    let mut created = values.clone();
    created["club_id"] = json!(7);
    created["created_by"] = json!(USER);
    assert_eq!(h.calls()[0].3, created);

    let uri = "/api/me/club-meetings/3";
    assert_eq!(h.call("PUT", uri, body).await.0, StatusCode::OK);
    assert_eq!(h.call("DELETE", uri, Value::Null).await.0, StatusCode::OK);
    let calls = h.calls();
    assert_eq!((calls[0].0.as_str(), &calls[0].3), ("PATCH", &values));
    assert_eq!(calls[1].0, "DELETE");
    assert!(calls.iter().all(|call| call.2.contains("id=eq.3")));
}

#[tokio::test]
async fn changing_a_meeting_without_permission_is_not_reported_as_saved() {
    let h = start(|_, _, _| Json(json!([])).into_response()).await;
    let uri = "/api/me/club-meetings/3";
    let body = json!({"starts_at": "2027-01-01T10:00:00Z"});
    assert_eq!(h.call("PUT", uri, body).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        h.call("DELETE", uri, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn invalid_input_or_no_session_never_reaches_supabase() {
    let h = start(|_, _, _| Json(json!(true)).into_response()).await;
    let many = vec![json!({"title": "x"}); 161];
    for (method, uri, body) in [
        ("POST", "/api/me/clubs/7/meetings", json!({})),
        (
            "POST",
            "/api/me/clubs/7/meetings",
            json!({"starts_at": "mañana"}),
        ),
        (
            "PUT",
            "/api/me/club-meetings/x",
            json!({"starts_at": "2027-01-01"}),
        ),
        ("DELETE", "/api/me/club-meetings/0", Value::Null),
        ("DELETE", "/api/me/clubs/x", Value::Null),
        ("DELETE", "/api/me/clubs/7/members/otra", Value::Null),
        (
            "PUT",
            "/api/me/clubs/7/members/22222222-2222-4222-8222-222222222222",
            json!({"role": "owner"}),
        ),
        ("PUT", "/api/me/clubs/7/settings", json!({"name": "Club"})),
        (
            "PUT",
            "/api/me/clubs/7/settings",
            json!({"visibility": "public", "banner_url": "javascript:x"}),
        ),
        ("PUT", "/api/me/clubs/7/chapters", json!({"chapters": []})),
        ("PUT", "/api/me/clubs/7/chapters", json!({"chapters": many})),
        (
            "PUT",
            "/api/me/clubs/7/chapters",
            json!({"chapters": [{"end_page": 5}, {"end_page": 5}]}),
        ),
        (
            "PUT",
            "/api/me/clubs/7/plan",
            json!({"next_unlock_at": "x"}),
        ),
        (
            "POST",
            "/api/me/clubs/7/bookmarks",
            json!({"user_id": OTHER, "label": " "}),
        ),
        ("DELETE", "/api/me/club-bookmarks/x", Value::Null),
    ] {
        assert_eq!(
            h.call(method, uri, body.clone()).await.0,
            StatusCode::BAD_REQUEST,
            "{method} {uri} {body}"
        );
        assert_eq!(
            h.send(method, uri, body, false).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn permission_and_date_errors_are_explained() {
    let h = start(|method, path, _| match (method, path) {
        (_, "rpc/delete_reading_club") => {
            pg(400, "P0001", "Solo la creadora puede eliminar el club.")
        }
        (_, "rpc/update_reading_club_plan") => pg(400, "22007", "invalid input syntax"),
        _ => pg(403, "42501", "new row violates row-level security"),
    })
    .await;
    let (status, body) = h.call("DELETE", "/api/me/clubs/7", Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "Solo la creadora puede eliminar el club.");
    let (status, _) = h
        .call(
            "PUT",
            "/api/me/clubs/7/plan",
            json!({"next_unlock_at": "9999-99-99"}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let meeting = json!({"starts_at": "2027-01-01T10:00:00Z"});
    let (status, body) = h.call("POST", "/api/me/clubs/7/meetings", meeting).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!body.to_string().contains("row-level"));
}
