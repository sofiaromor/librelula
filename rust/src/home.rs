//! Portada personal (`getHomeDashboardData` de `homeDashboardFastApi.js`).
//!
//! Reúne en una respuesta lo que el navegador pedía en unas quince consultas.
//! Todas van con el token de la sesión: RLS decide qué actividad se ve. Como en
//! la web, si falla una sección se queda vacía y el resto se muestra igual; si
//! falla la sesión o el perfil, la respuesta es un error.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Response,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

use crate::{
    ApiError, CatalogClient,
    clubs_hub::{BOOK_FIELDS, in_list, key, unique},
    session::{Failure, bearer_token, get_json, private, safe_uuid, send_json, unconfigured},
};

const PROFILE_FIELDS: &str = "id,legacy_id,username,display_name,avatar";
const DEFAULT_AVATAR: &str = "/images/avatar/avatar1.png";
const DEFAULT_PAGE_GOAL: f64 = 150.0;
const FEED_LIMIT: usize = 32;
const FRIENDS_LIMIT: usize = 6;

type ById = HashMap<String, Value>;

#[derive(Deserialize)]
pub struct HomeQuery {
    #[serde(default)]
    week_start: String,
    #[serde(default)]
    week_end: String,
}

/// Fecha ISO en UTC, como la que produce `toISOString()`.
fn iso_instant(value: &str) -> bool {
    (20..=24).contains(&value.len())
        && value.ends_with('Z')
        && value.as_bytes()[10] == b'T'
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'.' | b'T' | b'Z'))
}

fn text(row: &Value, field: &str) -> String {
    match row.get(field) {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn first_text(row: &Value, fields: &[&str]) -> Option<String> {
    fields.iter().map(|f| text(row, f)).find(|s| !s.is_empty())
}

fn number(row: &Value, field: &str) -> f64 {
    row.get(field)
        .and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()))
        .filter(|n: &f64| n.is_finite())
        .unwrap_or(0.0)
}

/// Número sin decimales sobrantes, como lo serializa JavaScript.
fn js_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn percent(row: &Value, field: &str) -> Value {
    js_number((number(row, field) + 0.5).floor().clamp(0.0, 100.0))
}

fn positive(row: &Value, field: &str) -> Value {
    js_number(number(row, field).max(0.0))
}

fn asset(value: String) -> String {
    let lower = value.to_ascii_lowercase();
    let absolute = ["http:", "https:", "data:", "blob:", "/"]
        .iter()
        .any(|p| lower.starts_with(p));
    if value.is_empty() || absolute {
        return value;
    }
    format!("/{}", value.strip_prefix("./").unwrap_or(&value))
}

fn avatar(row: &Value) -> String {
    match text(row, "avatar").as_str() {
        "" | "default.jpg" => DEFAULT_AVATAR.to_owned(),
        path => asset(path.to_owned()),
    }
}

fn profile_card(row: &Value) -> Value {
    json!({
        "id": row.get("id").cloned().unwrap_or(Value::Null),
        "legacy_id": js_number(number(row, "legacy_id")),
        "username": first_text(row, &["display_name", "username"]).unwrap_or_else(|| "Lectora".into()),
        "avatar": avatar(row),
    })
}

fn index(rows: &[Value], field: &str) -> ById {
    rows.iter()
        .filter_map(|row| Some((key(row.get(field))?, row.clone())))
        .collect()
}

struct Supabase<'a> {
    catalog: &'a CatalogClient,
    token: &'a str,
}

impl Supabase<'_> {
    /// Filas de una sección; un fallo la deja vacía, igual que en la web.
    async fn rows(&self, table: &str, query: &[(&str, String)]) -> Vec<Value> {
        get_json(
            self.catalog,
            self.token,
            &format!("/rest/v1/{table}"),
            query,
        )
        .await
        .unwrap_or_default()
    }

    async fn by_ids(&self, table: &str, fields: &str, column: &str, ids: &[String]) -> Vec<Value> {
        if ids.is_empty() {
            return Vec::new();
        }
        self.rows(
            table,
            &[("select", fields.to_owned()), (column, in_list(ids))],
        )
        .await
    }

    async fn books(&self, ids: &[String]) -> ById {
        let rows: Vec<Value> = self
            .by_ids("books", BOOK_FIELDS, "id", ids)
            .await
            .into_iter()
            .map(|mut book| {
                let (cover, pages) = (
                    asset(text(&book, "cover")),
                    js_number(number(&book, "pages")),
                );
                if let Some(object) = book.as_object_mut() {
                    object.insert("cover".into(), json!(cover));
                    object.insert("pages".into(), pages);
                }
                book
            })
            .collect();
        index(&rows, "id")
    }

    async fn signed_images(&self, paths: &[String]) -> HashMap<String, String> {
        if paths.is_empty() {
            return HashMap::new();
        }
        let signed: Vec<Value> = send_json(
            self.catalog,
            self.token,
            reqwest::Method::POST,
            "/storage/v1/object/sign/reader-post-images",
            &[],
            Some((
                &json!({"expiresIn": 3600, "paths": paths}),
                "return=representation",
            )),
        )
        .await
        .unwrap_or_default();
        signed
            .iter()
            .filter_map(|item| {
                let url = item
                    .get("signedURL")?
                    .as_str()
                    .filter(|u| u.starts_with('/'))?;
                Some((
                    item.get("path")?.as_str()?.to_owned(),
                    format!("{}/storage/v1{url}", self.catalog.rest_base).replace(' ', "%20"),
                ))
            })
            .collect()
    }

    /// Personas seguidas: identificadores y sus tarjetas por `legacy_id`.
    async fn following(&self, user_id: &str) -> (Vec<String>, ById) {
        let follows = self
            .rows(
                "user_follows",
                &[
                    ("select", "following_id".into()),
                    ("follower_id", format!("eq.{user_id}")),
                ],
            )
            .await;
        let ids = unique(follows.iter().map(|r| key(r.get("following_id"))));
        let cards: Vec<Value> = self
            .by_ids("profiles", PROFILE_FIELDS, "id", &ids)
            .await
            .iter()
            .map(profile_card)
            .filter(|card| card["legacy_id"] != json!(0))
            .collect();
        (ids, index(&cards, "legacy_id"))
    }

    async fn friends_reading(&self, friends: &ById) -> Vec<Value> {
        if friends.is_empty() {
            return Vec::new();
        }
        let mut ids: Vec<String> = friends.keys().cloned().collect();
        ids.sort();
        let rows = self
            .rows(
                "user_books",
                &[
                    (
                        "select",
                        "legacy_user_id,book_id,status,progress,started_at".into(),
                    ),
                    ("legacy_user_id", in_list(&ids)),
                    ("status", "in.(reading,rereading)".into()),
                    ("order", "started_at.desc.nullslast".into()),
                    ("limit", "30".into()),
                ],
            )
            .await;
        let books = self
            .books(&unique(rows.iter().map(|r| key(r.get("book_id")))))
            .await;
        let mut seen = HashSet::new();
        rows.iter()
            .filter_map(|row| {
                let person = key(row.get("legacy_user_id"))?;
                if seen.contains(&person) {
                    return None;
                }
                let profile = friends.get(&person)?;
                let book = books.get(&key(row.get("book_id"))?)?;
                seen.insert(person);
                Some(json!({
                    "profile": profile, "book": book, "progress": percent(row, "progress"),
                    "status": row.get("status"), "latest_update": null,
                }))
            })
            .take(FRIENDS_LIMIT)
            .collect()
    }

    async fn weekly(&self, legacy_id: &str, start: &str, end: &str) -> Value {
        let goal_query = [
            ("select", "page_goal".to_owned()),
            ("legacy_user_id", format!("eq.{legacy_id}")),
            ("limit", "1".to_owned()),
        ];
        let log_query = [
            ("select", "id,book_id,pages_delta,created_at".to_owned()),
            ("legacy_user_id", format!("eq.{legacy_id}")),
            ("created_at", format!("gte.{start}")),
            ("created_at", format!("lt.{end}")),
            ("order", "created_at.asc".to_owned()),
        ];
        let (goal, logs) = tokio::join!(
            self.rows("reading_weekly_goals", &goal_query),
            self.rows("reading_progress_log", &log_query),
        );
        let goal = goal
            .first()
            .filter(|row| !row["page_goal"].is_null())
            .map_or(DEFAULT_PAGE_GOAL, |row| number(row, "page_goal").max(1.0));
        json!({"page_goal": js_number(goal), "logs": logs})
    }

    async fn clubs(&self) -> Value {
        let rows: Vec<Value> = send_json(
            self.catalog,
            self.token,
            reqwest::Method::POST,
            "/rest/v1/rpc/reading_club_home_snapshot",
            &[],
            Some((&json!({}), "return=representation")),
        )
        .await
        .unwrap_or_default();
        clubs_snapshot(&rows)
    }

    async fn feed(&self, me: &Value) -> Vec<Value> {
        let user_books = "id,legacy_user_id,book_id";
        let post_query = [
            (
                "select",
                "id,author_id,body,book_id,spoiler,image_path,created_at".to_owned(),
            ),
            ("order", "created_at.desc".to_owned()),
            ("limit", "24".to_owned()),
        ];
        let progress_query = [
            ("select", "id,legacy_user_id,book_id,previous_progress,new_progress,pages_delta,note,spoiler,created_at".to_owned()),
            ("order", "created_at.desc".to_owned()),
            ("limit", "32".to_owned()),
        ];
        let review_query = [
            (
                "select",
                format!("{user_books},score,notes,started_at,finished_at,paused_at,dropped_at"),
            ),
            ("notes", "not.is.null".to_owned()),
            ("order", "finished_at.desc.nullslast".to_owned()),
            ("limit", "24".to_owned()),
        ];
        let status_query = [
            (
                "select",
                format!("{user_books},status,progress,started_at,finished_at"),
            ),
            ("status", "in.(reading,rereading,completed)".to_owned()),
            ("order", "started_at.desc.nullslast".to_owned()),
            ("limit", "32".to_owned()),
        ];
        let (posts, progress, reviews, statuses) = tokio::join!(
            self.rows("reader_posts", &post_query),
            self.rows("reading_progress_log", &progress_query),
            self.rows("user_books", &review_query),
            self.rows("user_books", &status_query),
        );
        let personal = || progress.iter().chain(&reviews).chain(&statuses);
        let author_ids = unique(posts.iter().map(|r| key(r.get("author_id"))));
        let legacy_ids = unique(personal().map(|r| key(r.get("legacy_user_id"))));
        let book_ids = unique(
            posts
                .iter()
                .chain(personal())
                .map(|r| key(r.get("book_id"))),
        );
        let images = unique(posts.iter().map(|r| key(r.get("image_path"))));
        let (authors, readers, books, images) = tokio::join!(
            self.by_ids("profiles", PROFILE_FIELDS, "id", &author_ids),
            self.by_ids("profiles", PROFILE_FIELDS, "legacy_id", &legacy_ids),
            self.books(&book_ids),
            self.signed_images(&images),
        );
        let mut cards: Vec<Value> = authors.iter().chain(&readers).map(profile_card).collect();
        // La propia tarjeta va la última para que sea la que cuente.
        cards.push(me.clone());
        let sources = Sources {
            by_id: index(&cards, "id"),
            by_legacy: index(&cards, "legacy_id"),
            books,
            images,
        };
        let mut items = sources.items(&posts, &progress, &reviews, &statuses);
        if items.is_empty() {
            return items;
        }
        let keys = in_list(&unique(items.iter().map(|i| key(i.get("key")))));
        let like_query = [
            ("select", "activity_key,user_id".to_owned()),
            ("activity_key", keys.clone()),
        ];
        let comment_query = [
            (
                "select",
                "id,activity_key,user_id,body,created_at".to_owned(),
            ),
            ("activity_key", keys),
            ("order", "created_at.asc".to_owned()),
        ];
        let (likes, comments) = tokio::join!(
            self.rows("reader_activity_likes", &like_query),
            self.rows("reader_activity_comments", &comment_query),
        );
        let commenters: Vec<Value> = self
            .by_ids(
                "profiles",
                PROFILE_FIELDS,
                "id",
                &unique(comments.iter().map(|c| key(c.get("user_id")))),
            )
            .await
            .iter()
            .map(profile_card)
            .collect();
        add_reactions(
            &mut items,
            &likes,
            &comments,
            &index(&commenters, "id"),
            &text(me, "id"),
        );
        items
    }
}

struct Sources {
    by_id: ById,
    by_legacy: ById,
    books: ById,
    images: HashMap<String, String>,
}

impl Sources {
    fn items(
        &self,
        posts: &[Value],
        progress: &[Value],
        reviews: &[Value],
        statuses: &[Value],
    ) -> Vec<Value> {
        let mut items: Vec<Value> = Vec::new();
        let book = |row: &Value| key(row.get("book_id")).and_then(|id| self.books.get(&id));
        let reader =
            |row: &Value| key(row.get("legacy_user_id")).and_then(|id| self.by_legacy.get(&id));
        for row in posts {
            let profile = key(row.get("author_id")).and_then(|id| self.by_id.get(&id));
            let body = text(row, "body");
            let (Some(profile), false) = (profile, body.is_empty()) else {
                continue;
            };
            items.push(activity(
                ("post", format!("post:{}", text(row, "id"))),
                (profile, book(row)),
                &text(row, "created_at"),
                json!({
                    "spoiler": row["spoiler"] == json!(true), "body": body,
                    "image_url": self.images.get(&text(row, "image_path")).cloned().unwrap_or_default(),
                }),
            ));
        }
        for row in progress {
            let (Some(profile), Some(book)) = (reader(row), book(row)) else {
                continue;
            };
            items.push(activity(
                ("progress", format!("progress:{}", text(row, "id"))),
                (profile, Some(book)),
                &text(row, "created_at"),
                json!({
                    "spoiler": row["spoiler"] == json!(true), "body": text(row, "note"),
                    "previous_progress": percent(row, "previous_progress"),
                    "progress": percent(row, "new_progress"),
                    "pages_delta": positive(row, "pages_delta"),
                }),
            ));
        }
        for row in reviews {
            let body = text(row, "notes");
            let date = first_text(
                row,
                &["finished_at", "started_at", "paused_at", "dropped_at"],
            );
            let (Some(profile), Some(book), Some(date), false) =
                (reader(row), book(row), date, body.is_empty())
            else {
                continue;
            };
            items.push(activity(
                ("review", format!("review:{}", text(row, "id"))),
                (profile, Some(book)),
                &date,
                json!({"body": body, "score": js_number(number(row, "score").clamp(0.0, 5.0))}),
            ));
        }
        for row in statuses {
            let completed = row["status"] == json!("completed");
            let order = if completed {
                ["finished_at", "started_at"]
            } else {
                ["started_at", "finished_at"]
            };
            let (Some(profile), Some(book), Some(date)) =
                (reader(row), book(row), first_text(row, &order))
            else {
                continue;
            };
            items.push(activity(
                (
                    if completed { "completed" } else { "started" },
                    format!("status:{}:{}:{date}", text(row, "id"), text(row, "status")),
                ),
                (profile, Some(book)),
                &date,
                json!({"progress": percent(row, "progress")}),
            ));
        }
        // Supabase devuelve las fechas en UTC: el orden del texto es el del tiempo.
        items.sort_by_key(|item| std::cmp::Reverse(text(item, "created_at")));
        let mut seen = HashSet::new();
        items.retain(|item| seen.insert(text(item, "key")));
        items.truncate(FEED_LIMIT);
        items
    }
}

fn activity(
    (kind, id): (&str, String),
    (profile, book): (&Value, Option<&Value>),
    created_at: &str,
    extra: Value,
) -> Value {
    let mut item = json!({
        "key": id, "type": kind, "profile": profile, "book": book,
        "created_at": created_at, "spoiler": false,
        "likes": 0, "liked": false, "comments": [], "comments_count": 0,
    });
    if let (Some(item), Value::Object(extra)) = (item.as_object_mut(), extra) {
        item.extend(extra);
    }
    item
}

fn add_reactions(
    items: &mut [Value],
    likes: &[Value],
    comments: &[Value],
    commenters: &ById,
    me: &str,
) {
    for item in items {
        let id = text(item, "key");
        let mine = |row: &&Value| text(row, "activity_key") == id;
        let likers: Vec<String> = likes
            .iter()
            .filter(mine)
            .map(|l| text(l, "user_id"))
            .collect();
        let thread: Vec<&Value> = comments.iter().filter(mine).collect();
        let latest: Vec<Value> = thread[thread.len().saturating_sub(2)..]
            .iter()
            .map(|c| {
                let author = text(c, "user_id");
                json!({
                    "id": c.get("id"), "body": text(c, "body"), "created_at": c.get("created_at"),
                    "profile": commenters.get(&author).cloned().unwrap_or_else(
                        || json!({"id": author, "username": "Lectora", "avatar": DEFAULT_AVATAR})),
                })
            })
            .collect();
        item["is_mine"] = json!(text(&item["profile"], "id") == me);
        item["likes"] = json!(likers.len());
        item["liked"] = json!(likers.iter().any(|id| id == me));
        item["comments_count"] = json!(thread.len());
        item["comments"] = json!(latest);
    }
}

fn clubs_snapshot(rows: &[Value]) -> Value {
    let or = |row: &Value, field: &str, fallback: &str| {
        first_text(row, &[field]).unwrap_or_else(|| fallback.to_owned())
    };
    let nullable = |row: &Value, field: &str| row.get(field).cloned().unwrap_or(Value::Null);
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut club = Map::new();
            club.insert("id".into(), json!(text(row, "club_id")));
            club.insert("name".into(), json!(or(row, "club_name", "Club de lectura")));
            let private = row["visibility"] == json!("private");
            club.insert("visibility".into(), json!(if private { "private" } else { "public" }));
            club.insert("role".into(), json!(or(row, "role", "member")));
            club.insert("current_chapter".into(), js_number(number(row, "current_chapter").max(1.0)));
            club.insert("current_page".into(), positive(row, "current_page"));
            club.insert("progress".into(), percent(row, "progress"));
            club.insert("joined_at".into(), nullable(row, "joined_at"));
            club.insert("total".into(), positive(row, "club_total"));
            club.insert("book".into(), key(row.get("book_id")).map_or(Value::Null, |id| json!({
                "id": id, "title": or(row, "book_title", "Lectura del club"),
                "author": text(row, "book_author"), "cover": asset(text(row, "book_cover")),
                "pages": positive(row, "book_pages"),
            })));
            club.insert("meeting".into(), first_text(row, &["next_meeting_at"]).map_or(Value::Null, |at| json!({
                "id": key(row.get("next_meeting_id")), "title": or(row, "next_meeting_title", "Reunión del club"),
                "starts_at": at, "ends_at": nullable(row, "next_meeting_ends_at"),
                "location": text(row, "next_meeting_location"),
                "event_type": or(row, "next_meeting_type", "meeting"),
            })));
            Value::Object(club)
        })
        .collect();
    let total = items
        .first()
        .and_then(|c| c["total"].as_i64())
        .filter(|n| *n > 0)
        .unwrap_or(items.len() as i64);
    json!({"total": total, "featured": items.first(), "items": items})
}

/// `GET /api/me/home?week_start=…&week_end=…`.
///
/// El navegador manda los límites de su semana porque dependen de su zona
/// horaria; con los registros devueltos reparte las páginas por día.
pub async fn home(
    State(catalog): State<Option<CatalogClient>>,
    Query(query): Query<HomeQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    if !iso_instant(&query.week_start) || !iso_instant(&query.week_end) {
        return Err(Failure::Invalid("La semana indicada no es válida.").into());
    }
    let user: Value = get_json(&catalog, token, "/auth/v1/user", &[]).await?;
    let user_id = text(&user, "id");
    if !safe_uuid(&user_id) {
        return Err(Failure::Unauthorized.into());
    }
    let profiles: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/profiles",
        &[
            ("select", PROFILE_FIELDS.to_owned()),
            ("id", format!("eq.{user_id}")),
        ],
    )
    .await?;
    // Defensa en profundidad: solo se acepta el perfil de esta misma sesión.
    let profile = profiles
        .iter()
        .find(|p| text(p, "id") == user_id && number(p, "legacy_id") > 0.0)
        .ok_or(Failure::NotFound("No se pudo cargar tu perfil lector."))?;
    let email = text(&user, "email");
    let name = |fields: &[&str]| {
        first_text(profile, fields)
            .or_else(|| (!email.is_empty()).then(|| email.clone()))
            .unwrap_or_else(|| "Lectora".into())
    };
    let mut me = profile_card(profile);
    me["username"] = json!(name(&["display_name", "username"]));
    let legacy_id = me["legacy_id"].to_string();

    let supabase = Supabase {
        catalog: &catalog,
        token,
    };
    let social = async {
        let (ids, friends) = supabase.following(&user_id).await;
        let reading = supabase.friends_reading(&friends).await;
        (ids, reading)
    };
    let ((following, friends_reading), mut feed, weekly, clubs) = tokio::join!(
        social,
        supabase.feed(&me),
        supabase.weekly(&legacy_id, &query.week_start, &query.week_end),
        supabase.clubs(),
    );
    for item in &mut feed {
        item["is_friend"] = json!(following.contains(&text(&item["profile"], "id")));
    }
    Ok(private(json!({
        "ok": true,
        "context": {
            "authId": user_id, "legacyId": me["legacy_id"], "username": me["username"],
            "profileUsername": name(&["username", "display_name"]),
            "email": email, "avatar": me["avatar"],
        },
        "weekly": weekly, "friendsReading": friends_reading, "feed": feed, "clubs": clubs,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_normalised_like_the_web() {
        assert_eq!(asset("./images/a.webp".into()), "/images/a.webp");
        assert_eq!(asset("HTTPS://x/a.png".into()), "HTTPS://x/a.png");
        assert_eq!(asset(String::new()), "");
        assert_eq!(avatar(&json!({"avatar": "default.jpg"})), DEFAULT_AVATAR);
        assert_eq!(percent(&json!({"p": "41.5"}), "p"), json!(42));
        assert_eq!(percent(&json!({"p": 180}), "p"), json!(100));
        assert_eq!(js_number(4.5), json!(4.5));
    }

    #[test]
    fn only_utc_instants_reach_the_filters() {
        assert!(iso_instant("2026-12-20T23:00:00.000Z"));
        for bad in ["", "2026-12-20", "2026-12-20T23:00:00.000Z&or=(id.gt.0)"] {
            assert!(!iso_instant(bad), "{bad}");
        }
    }
}
