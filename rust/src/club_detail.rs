//! Ficha de un club (`getClubDetail` de `frontend/src/lib/clubsApi.js`).
//!
//! Todo va con el token de la sesión. Además, aplica en el servidor el bloqueo
//! de spoilers por capítulo que la web solo aplica en la interfaz: la política
//! RLS de `reading_club_posts` deja leer a cualquier socia todos los mensajes,
//! así que la web descargaba también los de capítulos futuros. Aquí, para quien
//! no modera, los mensajes de capítulos posteriores a
//! `min(capítulo propio, capítulo abierto)` (la regla de
//! `reading_club_can_access_chapter`) llegan sin texto, cita, imagen ni
//! reacciones, con `locked: true`.

use axum::{
    extract::{Path, State},
    http::HeaderMap,
    response::Response,
};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

use crate::{
    ApiError, CatalogClient,
    clubs_hub::{
        BOOK_FIELDS, CLUB_FIELDS, PROFILE_FIELDS, encode_object_path, in_list, key,
        merge_legacy_profile, resolve_media, unique,
    },
    library_writes::js_number,
    session::{Failure, bearer_token, current_profile, get_json, private, send_json, unconfigured},
};

const MEMBER_FIELDS: &str = "club_id,user_id,role,status,current_chapter,current_page,progress,joined_at,last_general_chat_read_at";
const POST_FIELDS: &str = "id,club_id,reading_id,user_id,channel,chapter_number,content,quote_text,image_path,contains_spoilers,parent_post_id,created_at";
const POSTS_FETCHED: u32 = 240;
const POSTS_SHOWN: usize = 150;

fn number(value: Option<&Value>) -> f64 {
    let n = js_number(value);
    if n.is_finite() { n } else { 0.0 }
}

fn chapter_floor(value: Option<&Value>) -> i64 {
    (number(value) as i64).max(1)
}

/// Capítulo hasta el que puede leer esta socia, o `None` si modera (todo).
pub fn readable_chapter(membership: &Value, unlocked: i64) -> Option<i64> {
    match membership.get("role").and_then(Value::as_str) {
        Some("owner" | "moderator") => None,
        _ => Some(chapter_floor(membership.get("current_chapter")).min(unlocked.max(1))),
    }
}

/// Vacía un mensaje de un capítulo que esta socia aún no puede leer.
pub fn redact_if_locked(post: &mut Map<String, Value>, readable: Option<i64>) {
    let Some(limit) = readable else { return };
    let is_chapter = post.get("channel").and_then(Value::as_str) == Some("chapter");
    let chapter = post.get("chapter_number").map(|v| number(Some(v)) as i64);
    if is_chapter && chapter.is_some_and(|c| c > limit) {
        post.insert("content".into(), json!(""));
        post.insert("quote_text".into(), Value::Null);
        post.insert("image_path".into(), Value::Null);
        post.insert("image_url".into(), json!(""));
        post.insert("reactions".into(), json!([]));
        post.insert("heart_count".into(), json!(0));
        post.insert("leaf_count".into(), json!(0));
        post.insert("liked_by_me".into(), json!(false));
        post.insert("leafed_by_me".into(), json!(false));
        post.insert("locked".into(), json!(true));
    }
}

/// `clubMediaUrl`: URL pública de `club-media` (las externas se dejan igual).
fn post_image_url(base: &str, path: Option<&Value>) -> String {
    let clean = path.and_then(Value::as_str).unwrap_or_default().trim();
    if clean.is_empty() {
        return String::new();
    }
    let lower = clean.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return clean.to_owned();
    }
    encode_object_path(clean.trim_start_matches('/'))
        .map(|p| format!("{base}/storage/v1/object/public/club-media/{p}"))
        .unwrap_or_default()
}

fn clamp_progress(value: Option<&Value>) -> Value {
    match value {
        None | Some(Value::Null) => Value::Null,
        v => json!(number(v).clamp(0.0, 100.0)),
    }
}

/// `latestBookUpdates`: última actualización lectora de cada socia.
fn latest_update(row: &Value) -> Value {
    json!({
        "id": key(row.get("entry_id")).unwrap_or_default(),
        "source": row.get("source").and_then(Value::as_str).unwrap_or("progress"),
        "body": row.get("body").and_then(Value::as_str).unwrap_or_default().trim(),
        "previous_progress": clamp_progress(row.get("previous_progress")),
        "progress": clamp_progress(row.get("progress")),
        "pages_delta": number(row.get("pages_delta")).max(0.0),
        "spoiler": row.get("spoiler").is_some_and(|v| v.as_bool().unwrap_or(!v.is_null())),
        "created_at": row.get("created_at").cloned().unwrap_or(Value::Null),
    })
}

/// Estantería del club (`reading_club_bookshelf`), como la web.
fn library_row(row: &Value, profiles: &HashMap<String, Value>) -> Value {
    let reviews: Vec<Value> = row
        .get("reviews")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|review| {
            let mut out = review.as_object().cloned().unwrap_or_default();
            let score = match review.get("score") {
                None | Some(Value::Null) => Value::Null,
                v => json!(js_number(v)),
            };
            out.insert("score".into(), score);
            let profile = key(review.get("profile_id")).and_then(|id| profiles.get(&id).cloned());
            out.insert("profile".into(), profile.unwrap_or(Value::Null));
            Value::Object(out)
        })
        .collect();
    let text = |k: &str, fallback: &str| {
        row.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
            .to_owned()
    };
    let pages = number(row.get("book_pages"));
    json!({
        "id": number(row.get("reading_id")),
        "status": row.get("reading_status").cloned().unwrap_or(Value::Null),
        "started_at": row.get("started_at").filter(|v| v.as_str().is_some_and(|s| !s.is_empty())).cloned().unwrap_or(Value::Null),
        "finished_at": row.get("finished_at").filter(|v| v.as_str().is_some_and(|s| !s.is_empty())).cloned().unwrap_or(Value::Null),
        "participant_count": number(row.get("participant_count")).max(0.0),
        "rating_count": number(row.get("rating_count")).max(0.0),
        "review_count": number(row.get("review_count")).max(0.0),
        "avg_rating": match row.get("avg_rating") { None | Some(Value::Null) => Value::Null, v => json!(js_number(v)) },
        "book": {
            "id": row.get("book_id").cloned().unwrap_or(Value::Null),
            "title": text("book_title", "Libro del club"),
            "author": text("book_author", ""),
            "cover": text("book_cover", ""),
            "pages": if pages > 0.0 { json!(pages) } else { Value::Null },
        },
        "reviews": reviews,
    })
}

async fn profiles_by_ids(
    catalog: &CatalogClient,
    token: &str,
    ids: &[String],
) -> Result<HashMap<String, Value>, Failure> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<Value> = get_json(
        catalog,
        token,
        "/rest/v1/profiles",
        &[("select", PROFILE_FIELDS.to_owned()), ("id", in_list(ids))],
    )
    .await?;
    let legacy_ids = unique(rows.iter().map(|p| key(p.get("legacy_id"))));
    // Como la web: si `legacy_users` no se puede leer, se usan los perfiles tal cual.
    let legacy: HashMap<String, Value> = if legacy_ids.is_empty() {
        HashMap::new()
    } else {
        get_json::<Vec<Value>>(
            catalog,
            token,
            "/rest/v1/legacy_users",
            &[
                ("select", "legacy_id,username,avatar,bio".to_owned()),
                ("legacy_id", in_list(&legacy_ids)),
            ],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .filter_map(|r| Some((key(r.get("legacy_id"))?, r)))
                .collect()
        })
        .unwrap_or_default()
    };
    Ok(rows
        .into_iter()
        .filter_map(|p| {
            let id = key(p.get("id"))?;
            let l = key(p.get("legacy_id")).and_then(|k| legacy.get(&k));
            Some((id, merge_legacy_profile(p, l)))
        })
        .collect())
}

async fn rpc<T: for<'de> serde::Deserialize<'de>>(
    catalog: &CatalogClient,
    token: &str,
    name: &str,
    body: Value,
) -> Result<T, Failure> {
    send_json(
        catalog,
        token,
        reqwest::Method::POST,
        &format!("/rest/v1/rpc/{name}"),
        &[],
        Some((&body, "return=representation")),
    )
    .await
}

/// `GET /api/me/clubs/{club_id}`.
pub async fn club_detail(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(club_id): Path<String>,
) -> Result<Response, ApiError> {
    let id: i64 = club_id
        .trim()
        .parse()
        .ok()
        .filter(|n| *n > 0)
        .ok_or(Failure::Invalid("Club no válido."))?;
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let session = current_profile(&catalog, token)
        .await?
        .ok_or(Failure::Unauthorized)?;
    let user_id = key(session.get("id")).ok_or(Failure::Unauthorized)?;
    let profile = profiles_by_ids(&catalog, token, std::slice::from_ref(&user_id))
        .await?
        .remove(&user_id)
        .ok_or(Failure::Unauthorized)?;
    let by_club = |select: &str| {
        vec![
            ("select", select.to_owned()),
            ("club_id", format!("eq.{id}")),
        ]
    };

    let clubs: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/reading_clubs",
        &[
            ("select", CLUB_FIELDS.to_owned()),
            ("id", format!("eq.{id}")),
        ],
    )
    .await?;
    let club = clubs
        .into_iter()
        .next()
        .ok_or(Failure::NotFound("No se pudo abrir el club."))?;
    let mut membership_query = by_club(MEMBER_FIELDS);
    membership_query.push(("user_id", format!("eq.{user_id}")));
    let membership: Option<Value> = get_json::<Vec<Value>>(
        &catalog,
        token,
        "/rest/v1/reading_club_members",
        &membership_query,
    )
    .await?
    .into_iter()
    .next();

    let mut club_out = club.as_object().cloned().unwrap_or_default();
    let banner = resolve_media(&catalog, token, club.get("banner_url")).await;
    let icon = resolve_media(&catalog, token, club.get("icon_url")).await;
    club_out.insert("banner_asset_url".into(), json!(banner));
    club_out.insert("icon_asset_url".into(), json!(icon));
    let book: Value = match key(club.get("current_book_id")) {
        Some(book_id) => get_json::<Vec<Value>>(
            &catalog,
            token,
            "/rest/v1/books",
            &[
                ("select", BOOK_FIELDS.to_owned()),
                ("id", in_list(&[book_id])),
            ],
        )
        .await?
        .into_iter()
        .next()
        .unwrap_or(Value::Null),
        None => Value::Null,
    };
    club_out.insert("book".into(), book);

    let active = membership
        .as_ref()
        .filter(|m| m.get("status").and_then(Value::as_str) == Some("active"));
    let Some(membership) = active.cloned() else {
        // Quien no es socia no recibe el código de invitación.
        club_out.remove("invite_code");
        return Ok(private(json!({
            "ok": true, "club": club_out, "membership": null, "profile": profile,
            "members": [], "chapters": [], "posts": [], "meetings": [],
        })));
    };

    let mut members_query = by_club(MEMBER_FIELDS);
    members_query.extend([
        ("status", "eq.active".to_owned()),
        ("order", "joined_at.asc".to_owned()),
    ]);
    let members: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/reading_club_members",
        &members_query,
    )
    .await?;
    let mut chapters_query = by_club("id,club_id,chapter_number,title,end_page");
    chapters_query.push(("order", "chapter_number.asc".to_owned()));
    let chapters: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/reading_club_chapters",
        &chapters_query,
    )
    .await?;
    let mut posts_query = by_club(POST_FIELDS);
    posts_query.extend([
        ("order", "created_at.desc".to_owned()),
        ("limit", POSTS_FETCHED.to_string()),
    ]);
    let posts: Vec<Value> =
        get_json(&catalog, token, "/rest/v1/reading_club_posts", &posts_query).await?;
    let mut meetings_query = by_club(
        "id,club_id,title,starts_at,ends_at,location,description,event_type,created_at,updated_at",
    );
    meetings_query.extend([
        ("order", "starts_at.asc".to_owned()),
        ("limit", "120".to_owned()),
    ]);
    let meetings: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/reading_club_meetings",
        &meetings_query,
    )
    .await?;
    let mut achievements_query =
        by_club("id,club_id,user_id,badge_key,label,description,image_url,awarded_at");
    achievements_query.push(("order", "awarded_at.desc".to_owned()));
    let achievements: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/reading_club_member_achievements",
        &achievements_query,
    )
    .await?;
    let unlocked_rpc: Result<Value, Failure> = rpc(
        &catalog,
        token,
        "reading_club_unlocked_chapter",
        json!({"p_club_id": id}),
    )
    .await;
    let shelf: Vec<Value> = rpc(
        &catalog,
        token,
        "reading_club_bookshelf",
        json!({"p_club_id": id}),
    )
    .await?;
    let unread: Value = rpc(
        &catalog,
        token,
        "reading_club_general_unread_count",
        json!({"p_club_id": id}),
    )
    .await?;

    let unlocked = match &unlocked_rpc {
        Ok(v) => (number(Some(v)) as i64).max(1),
        Err(_) => chapter_floor(club.get("reading_plan_unlocked_chapter")),
    };
    club_out.insert("unlocked_chapter".into(), json!(unlocked));

    let current_reading = shelf
        .iter()
        .find(|r| r.get("reading_status").and_then(Value::as_str) == Some("current"));
    let current_id = current_reading.and_then(|r| key(r.get("reading_id")));
    let mut posts: Vec<Value> = posts
        .into_iter()
        .filter(|p| match &current_id {
            Some(current) => key(p.get("reading_id")).as_ref() == Some(current),
            None => p.get("reading_id").is_none_or(Value::is_null),
        })
        .take(POSTS_SHOWN)
        .collect();
    posts.reverse();

    let reviewer_ids = shelf
        .iter()
        .flat_map(|r| {
            r.get("reviews")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .map(|review| key(review.get("profile_id")));
    let profile_ids = unique(
        members
            .iter()
            .map(|m| key(m.get("user_id")))
            .chain(posts.iter().map(|p| key(p.get("user_id"))))
            .chain(reviewer_ids),
    );
    let profiles = profiles_by_ids(&catalog, token, &profile_ids).await?;
    let post_ids = unique(posts.iter().map(|p| key(p.get("id"))));
    let reactions: Vec<Value> = if post_ids.is_empty() {
        Vec::new()
    } else {
        get_json(
            &catalog,
            token,
            "/rest/v1/reading_club_post_reactions",
            &[
                ("select", "post_id,user_id,reaction".to_owned()),
                ("post_id", in_list(&post_ids)),
            ],
        )
        .await?
    };
    let member_ids = unique(members.iter().map(|m| key(m.get("user_id"))));
    let latest: HashMap<String, Value> = match key(club.get("current_book_id")) {
        Some(book_id) if !member_ids.is_empty() => rpc::<Vec<Value>>(
            &catalog,
            token,
            "reader_book_latest_updates",
            json!({"p_book_id": book_id, "p_profile_ids": member_ids}),
        )
        .await
        .map(|rows| {
            rows.iter()
                .filter_map(|r| Some((key(r.get("profile_id"))?, latest_update(r))))
                .collect()
        })
        .unwrap_or_default(),
        _ => HashMap::new(),
    };

    let mut by_post: HashMap<String, Vec<Value>> = HashMap::new();
    for reaction in reactions {
        if let Some(k) = key(reaction.get("post_id")) {
            by_post.entry(k).or_default().push(reaction);
        }
    }
    let readable = readable_chapter(&membership, unlocked);
    let posts: Vec<Value> = posts
        .into_iter()
        .map(|post| {
            let mut out = post.as_object().cloned().unwrap_or_default();
            let reactions = key(post.get("id"))
                .and_then(|k| by_post.get(&k).cloned())
                .unwrap_or_default();
            let count = |kind: &str| {
                reactions
                    .iter()
                    .filter(|r| r.get("reaction").and_then(Value::as_str) == Some(kind))
                    .count()
            };
            let mine = |kind: &str| {
                reactions.iter().any(|r| {
                    r.get("reaction").and_then(Value::as_str) == Some(kind)
                        && r.get("user_id").and_then(Value::as_str) == Some(user_id.as_str())
                })
            };
            out.insert(
                "profile".into(),
                key(post.get("user_id"))
                    .and_then(|u| profiles.get(&u).cloned())
                    .unwrap_or(Value::Null),
            );
            out.insert(
                "image_url".into(),
                json!(post_image_url(&catalog.rest_base, post.get("image_path"))),
            );
            out.insert("heart_count".into(), json!(count("heart")));
            out.insert("leaf_count".into(), json!(count("leaf")));
            out.insert("liked_by_me".into(), json!(mine("heart")));
            out.insert("leafed_by_me".into(), json!(mine("leaf")));
            out.insert("reactions".into(), json!(reactions));
            redact_if_locked(&mut out, readable);
            Value::Object(out)
        })
        .collect();
    let members: Vec<Value> = members
        .into_iter()
        .map(|member| {
            let mut out = member.as_object().cloned().unwrap_or_default();
            let uid = key(member.get("user_id"));
            out.insert(
                "profile".into(),
                uid.as_ref()
                    .and_then(|u| profiles.get(u).cloned())
                    .unwrap_or(Value::Null),
            );
            out.insert(
                "latest_book_update".into(),
                uid.as_ref()
                    .and_then(|u| latest.get(u).cloned())
                    .unwrap_or(Value::Null),
            );
            Value::Object(out)
        })
        .collect();
    let library: Vec<Value> = shelf
        .iter()
        .map(|row| library_row(row, &profiles))
        .collect();

    Ok(private(json!({
        "ok": true,
        "profile": profile,
        "club": club_out,
        "membership": membership,
        "members": members,
        "chapters": chapters,
        "posts": posts,
        "meetings": meetings,
        "achievements": achievements,
        "library": library,
        "generalUnreadCount": number(Some(&unread)).max(0.0) as i64,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(channel: &str, chapter: Option<i64>) -> Map<String, Value> {
        json!({"channel": channel, "chapter_number": chapter, "content": "Muere el protagonista",
               "quote_text": "cita", "image_path": "1/x.png", "image_url": "u", "reactions": [{"reaction": "heart"}],
               "heart_count": 1}).as_object().cloned().unwrap()
    }

    #[test]
    fn readable_chapter_follows_can_access_chapter() {
        assert_eq!(
            readable_chapter(&json!({"role": "member", "current_chapter": 5}), 3),
            Some(3)
        );
        assert_eq!(
            readable_chapter(&json!({"role": "member", "current_chapter": 2}), 9),
            Some(2)
        );
        assert_eq!(
            readable_chapter(&json!({"role": "member", "current_chapter": 0}), 9),
            Some(1)
        );
        assert_eq!(
            readable_chapter(&json!({"role": "moderator", "current_chapter": 1}), 1),
            None
        );
        assert_eq!(readable_chapter(&json!({"role": "owner"}), 1), None);
    }

    #[test]
    fn future_chapter_posts_are_emptied_for_members_only() {
        let mut future = post("chapter", Some(4));
        redact_if_locked(&mut future, Some(3));
        assert_eq!(
            (
                future["content"].clone(),
                future["quote_text"].clone(),
                future["image_url"].clone()
            ),
            (json!(""), Value::Null, json!(""))
        );
        assert_eq!(
            (
                future["reactions"].clone(),
                future["heart_count"].clone(),
                future["locked"].clone()
            ),
            (json!([]), json!(0), json!(true))
        );
        assert_eq!(
            future["chapter_number"], 4,
            "la interfaz necesita el capítulo para su aviso"
        );

        for (mut p, readable) in [
            (post("chapter", Some(3)), Some(3)),
            (post("general", None), Some(1)),
            (post("chapter", Some(9)), None),
        ] {
            redact_if_locked(&mut p, readable);
            assert_eq!(p["content"], "Muere el protagonista");
            assert!(p.get("locked").is_none());
        }
    }

    #[test]
    fn post_images_and_shelf_rows_follow_the_web() {
        assert_eq!(
            post_image_url("https://x.co", Some(&json!("1/a b.png"))),
            "https://x.co/storage/v1/object/public/club-media/1/a%20b.png"
        );
        assert_eq!(
            post_image_url("https://x.co", Some(&json!("https://otra.web/i.png"))),
            "https://otra.web/i.png"
        );
        assert_eq!(post_image_url("https://x.co", Some(&json!("1/../x"))), "");
        let profiles = HashMap::from([("p1".to_owned(), json!({"id": "p1", "username": "ana"}))]);
        let row = library_row(
            &json!({"reading_id": "3", "reading_status": "past", "book_title": "", "book_pages": 0,
            "avg_rating": "4.5", "reviews": [{"profile_id": "p1", "score": "4"}]}),
            &profiles,
        );
        assert_eq!(
            (
                row["id"].clone(),
                row["book"]["title"].clone(),
                row["book"]["pages"].clone()
            ),
            (json!(3.0), json!("Libro del club"), Value::Null)
        );
        assert_eq!(
            (
                row["avg_rating"].clone(),
                row["reviews"][0]["score"].clone()
            ),
            (json!(4.5), json!(4.0))
        );
        assert_eq!(row["reviews"][0]["profile"]["username"], "ana");
    }
}
