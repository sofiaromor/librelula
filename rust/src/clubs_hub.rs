//! Pantalla «Mis clubes» (`getClubsHub` de `frontend/src/lib/clubsApi.js`).
//!
//! Va siempre con el token de la sesión, así que RLS decide qué clubes, socios
//! y archivos de Storage se ven. Diferencia con la web: los clubes de
//! «Descubrir» (de los que no eres socia) no incluyen `invite_code`, que solo
//! se usa dentro de un club propio.

use axum::{extract::State, http::HeaderMap, response::Response};
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::{
    ApiError, CatalogClient,
    session::{Failure, bearer_token, current_profile, get_json, private, send_json, unconfigured},
};

pub(crate) const CLUB_FIELDS: &str = "id,owner_id,name,description,visibility,current_book_id,banner_url,icon_url,accent_color,invite_code,next_meeting_at,meeting_label,rules,reading_plan_enabled,reading_plan_unlocked_chapter,reading_plan_next_unlock_at,reading_plan_interval_days,reading_plan_chapters_per_period,created_at,updated_at";
pub(crate) const PROFILE_FIELDS: &str = "id,legacy_id,username,display_name,avatar";
pub(crate) const BOOK_FIELDS: &str = "id,title,author,cover,pages,genre,year,saga_name,saga_number";
const MEMBERSHIP_FIELDS: &str =
    "club_id,role,status,current_chapter,current_page,progress,joined_at";
const DISCOVER_LIMIT: u32 = 18;
const MEDIA_BUCKET: &str = "club-media";
const SIGNED_SECONDS: u32 = 3600;

/// Clave de texto como `String(value)` en JavaScript.
pub(crate) fn key(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        _ => None,
    }
}

pub(crate) fn unique(values: impl IntoIterator<Item = Option<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values.into_iter().flatten() {
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

/// Lista PostgREST `in.("a","b")` con cada valor entre comillas y escapado.
pub fn in_list(values: &[String]) -> String {
    let quoted: Vec<String> = values
        .iter()
        .map(|v| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    format!("in.({})", quoted.join(","))
}

fn is_placeholder_avatar(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "" | "default.jpg"
            | "default.png"
            | "images/avatar/default.jpg"
            | "images/avatar/avatar1.png"
    )
}

/// `mergeLegacyProfileData` para un perfil.
pub fn merge_legacy_profile(mut profile: Value, legacy: Option<&Value>) -> Value {
    let text = |v: Option<&Value>, k: &str| {
        v.and_then(|v| v.get(k))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let own_avatar = text(Some(&profile), "avatar");
    let legacy_avatar = text(legacy, "avatar");
    let avatar = if is_placeholder_avatar(&own_avatar) && !is_placeholder_avatar(&legacy_avatar) {
        legacy_avatar
    } else if !own_avatar.is_empty() {
        own_avatar
    } else if !legacy_avatar.is_empty() {
        legacy_avatar
    } else {
        "images/avatar/avatar1.png".to_owned()
    };
    let username = [text(Some(&profile), "username"), text(legacy, "username")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "lectora".to_owned());
    if let Some(object) = profile.as_object_mut() {
        object.insert("username".into(), json!(username));
        object.insert("avatar".into(), json!(avatar));
    }
    profile
}

/// `clubMediaObjectPath`: ruta dentro de `club-media`, o vacía si es otra URL.
pub fn media_object_path(value: &str) -> String {
    let clean = value.trim().split('?').next().unwrap_or_default();
    for marker in [
        "/storage/v1/object/public/club-media/",
        "/storage/v1/object/sign/club-media/",
        "/storage/v1/object/authenticated/club-media/",
    ] {
        if let Some(index) = clean.find(marker) {
            return clean[index + marker.len()..]
                .trim_start_matches('/')
                .to_owned();
        }
    }
    let lower = clean.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return String::new();
    }
    clean.trim_start_matches('/').to_owned()
}

/// Codifica cada segmento de la ruta del objeto para la URL de Storage.
pub(crate) fn encode_object_path(path: &str) -> Option<String> {
    let segments: Vec<&str> = path.split('/').collect();
    if segments
        .iter()
        .any(|s| s.is_empty() || *s == "." || *s == "..")
    {
        return None;
    }
    Some(
        segments
            .iter()
            .map(|segment| {
                segment
                    .bytes()
                    .map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                            (b as char).to_string()
                        }
                        _ => format!("%{b:02X}"),
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// `resolveClubMediaAsset`: URL firmada si se puede; si no, la pública.
pub(crate) async fn resolve_media(
    catalog: &CatalogClient,
    token: &str,
    value: Option<&Value>,
) -> String {
    let raw = value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    if raw.is_empty() {
        return raw;
    }
    let path = media_object_path(&raw);
    let Some(encoded) = (!path.is_empty())
        .then(|| encode_object_path(&path))
        .flatten()
    else {
        return raw;
    };
    let signed: Result<Value, Failure> = send_json(
        catalog,
        token,
        reqwest::Method::POST,
        &format!("/storage/v1/object/sign/{MEDIA_BUCKET}/{encoded}"),
        &[],
        Some((
            &json!({"expiresIn": SIGNED_SECONDS}),
            "return=representation",
        )),
    )
    .await;
    if let Some(signed) = signed
        .ok()
        .and_then(|v| {
            v.get("signedURL")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .filter(|s| s.starts_with('/'))
    {
        return format!("{}/storage/v1{signed}", catalog.rest_base);
    }
    format!(
        "{}/storage/v1/object/public/{MEDIA_BUCKET}/{encoded}",
        catalog.rest_base
    )
}

/// `decorateClubs`, más la próxima cita recalculada cuando la hay.
pub fn decorate(
    clubs: &[Value],
    memberships: &[Value],
    books: &[Value],
    counts: &[Value],
    next_meetings: Option<&[Value]>,
    profile_id: &str,
) -> Vec<Value> {
    let books: HashMap<String, &Value> = books
        .iter()
        .filter_map(|b| Some((key(b.get("id"))?, b)))
        .collect();
    let members: HashMap<String, &Value> = memberships
        .iter()
        .filter_map(|m| Some((key(m.get("club_id"))?, m)))
        .collect();
    let counts: HashMap<String, i64> = counts
        .iter()
        .filter_map(|r| {
            let n = r
                .get("member_count")
                .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()));
            Some((
                key(r.get("club_id"))?,
                n.filter(|n| n.is_finite()).unwrap_or(0.0).max(0.0) as i64,
            ))
        })
        .collect();
    let meetings: Option<HashMap<String, Value>> = next_meetings.map(|rows| {
        rows.iter()
            .filter_map(|r| {
                Some((
                    key(r.get("club_id"))?,
                    r.get("next_meeting_at").cloned().unwrap_or(Value::Null),
                ))
            })
            .collect()
    });
    clubs
        .iter()
        .map(|club| {
            let id = key(club.get("id")).unwrap_or_default();
            let membership = members.get(&id).map(|m| (*m).clone());
            let mut out = club.as_object().cloned().unwrap_or_default();
            if let Some(next) = meetings.as_ref().and_then(|m| m.get(&id)) {
                out.insert("next_meeting_at".into(), next.clone());
            }
            let book =
                key(club.get("current_book_id")).and_then(|b| books.get(&b).map(|b| (*b).clone()));
            let is_member = membership
                .as_ref()
                .and_then(|m| m.get("status"))
                .and_then(Value::as_str)
                == Some("active");
            let is_owner = club.get("owner_id").and_then(Value::as_str) == Some(profile_id)
                || membership
                    .as_ref()
                    .and_then(|m| m.get("role"))
                    .and_then(Value::as_str)
                    == Some("owner");
            out.insert("book".into(), book.unwrap_or(Value::Null));
            out.insert("membership".into(), membership.unwrap_or(Value::Null));
            out.insert(
                "member_count".into(),
                json!(counts.get(&id).copied().unwrap_or(0)),
            );
            out.insert("is_member".into(), json!(is_member));
            out.insert("is_owner".into(), json!(is_owner));
            Value::Object(out)
        })
        .collect()
}

/// `GET /api/me/clubs`.
pub async fn clubs_hub(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).ok_or(Failure::Unauthorized)?;
    let session = current_profile(&catalog, token)
        .await?
        .ok_or(Failure::Unauthorized)?;
    let user_id = session
        .get("id")
        .and_then(Value::as_str)
        .ok_or(Failure::Unauthorized)?
        .to_owned();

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
    let profile = profiles
        .into_iter()
        .find(|p| p.get("id").and_then(Value::as_str) == Some(user_id.as_str()))
        .ok_or(Failure::Unauthorized)?;
    let legacy = match key(profile.get("legacy_id")) {
        Some(legacy_id) => get_json::<Vec<Value>>(
            &catalog,
            token,
            "/rest/v1/legacy_users",
            &[
                ("select", "legacy_id,username,avatar,bio".to_owned()),
                ("legacy_id", in_list(&[legacy_id])),
            ],
        )
        .await
        .ok()
        .and_then(|rows| rows.into_iter().next()),
        None => None,
    };
    let profile = merge_legacy_profile(profile, legacy.as_ref());

    let memberships: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/reading_club_members",
        &[
            ("select", MEMBERSHIP_FIELDS.to_owned()),
            ("user_id", format!("eq.{user_id}")),
            ("status", "eq.active".to_owned()),
            ("order", "joined_at.desc".to_owned()),
        ],
    )
    .await?;
    let public: Vec<Value> = get_json(
        &catalog,
        token,
        "/rest/v1/reading_clubs",
        &[
            ("select", CLUB_FIELDS.to_owned()),
            ("visibility", "eq.public".to_owned()),
            ("order", "created_at.desc".to_owned()),
            ("limit", DISCOVER_LIMIT.to_string()),
        ],
    )
    .await?;
    // Defensa en profundidad: «Descubrir» nunca muestra un club privado.
    let public: Vec<Value> = public
        .into_iter()
        .filter(|c| c.get("visibility").and_then(Value::as_str) == Some("public"))
        .collect();
    let member_ids = unique(memberships.iter().map(|m| key(m.get("club_id"))));
    let member_clubs: Vec<Value> = if member_ids.is_empty() {
        Vec::new()
    } else {
        get_json(
            &catalog,
            token,
            "/rest/v1/reading_clubs",
            &[
                ("select", CLUB_FIELDS.to_owned()),
                ("id", in_list(&member_ids)),
            ],
        )
        .await?
    };

    let mut all: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for club in member_clubs.iter().chain(public.iter()) {
        if let Some(id) = key(club.get("id"))
            && !seen.contains(&id)
        {
            seen.push(id);
            all.push(club.clone());
        }
    }
    let book_ids = unique(all.iter().map(|c| key(c.get("current_book_id"))));
    let numeric_ids: Vec<i64> = seen.iter().filter_map(|id| id.parse().ok()).collect();
    let books: Vec<Value> = if book_ids.is_empty() {
        Vec::new()
    } else {
        get_json(
            &catalog,
            token,
            "/rest/v1/books",
            &[
                ("select", BOOK_FIELDS.to_owned()),
                ("id", in_list(&book_ids)),
            ],
        )
        .await?
    };
    let rpc = |name: &str| format!("/rest/v1/rpc/{name}");
    let body = json!({"p_club_ids": numeric_ids});
    let (counts, next): (Vec<Value>, Option<Vec<Value>>) = if numeric_ids.is_empty() {
        (Vec::new(), Some(Vec::new()))
    } else {
        let counts = send_json(
            &catalog,
            token,
            reqwest::Method::POST,
            &rpc("reading_club_member_counts"),
            &[],
            Some((&body, "return=representation")),
        )
        .await?;
        // Como la web: si no se puede recalcular la próxima cita, se usa la guardada.
        let next = send_json(
            &catalog,
            token,
            reqwest::Method::POST,
            &rpc("reading_club_next_meetings"),
            &[],
            Some((&body, "return=representation")),
        )
        .await
        .ok();
        (counts, next)
    };

    let profile_id = profile
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let decorated = decorate(
        &all,
        &memberships,
        &books,
        &counts,
        next.as_deref(),
        &profile_id,
    );
    let mut by_id: HashMap<String, Value> = HashMap::new();
    for mut club in decorated {
        let banner = resolve_media(&catalog, token, club.get("banner_url")).await;
        let icon = resolve_media(&catalog, token, club.get("icon_url")).await;
        if let Some(object) = club.as_object_mut() {
            object.insert("banner_asset_url".into(), json!(banner));
            object.insert("icon_asset_url".into(), json!(icon));
        }
        if let Some(id) = key(club.get("id")) {
            by_id.insert(id, club);
        }
    }
    let my_clubs: Vec<Value> = member_ids
        .iter()
        .filter_map(|id| by_id.get(id).cloned())
        .collect();
    let discover: Vec<Value> = public
        .iter()
        .filter_map(|c| by_id.get(&key(c.get("id"))?).cloned())
        .filter(|c| c.get("is_member") != Some(&Value::Bool(true)))
        .map(|mut c| {
            if let Some(object) = c.as_object_mut() {
                object.remove("invite_code");
            }
            c
        })
        .collect();
    Ok(private(
        json!({"ok": true, "profile": profile, "myClubs": my_clubs, "discoverClubs": discover}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_paths_follow_the_web() {
        assert_eq!(
            media_object_path(
                "https://x.supabase.co/storage/v1/object/public/club-media/1/banner.png?v=2"
            ),
            "1/banner.png"
        );
        assert_eq!(media_object_path("/1/icon.png"), "1/icon.png");
        assert_eq!(media_object_path("https://otra.web/imagen.png"), "");
        assert_eq!(
            encode_object_path("1/mi banner.png").as_deref(),
            Some("1/mi%20banner.png")
        );
        assert_eq!(encode_object_path("1/../secreto"), None);
    }

    #[test]
    fn in_lists_quote_every_value() {
        assert_eq!(
            in_list(&["a,b".into(), "c\"d".into()]),
            r#"in.("a,b","c\"d")"#
        );
    }

    #[test]
    fn legacy_profile_data_fills_gaps_like_the_web() {
        let merged = merge_legacy_profile(
            json!({"id": "u", "username": "", "avatar": "default.jpg"}),
            Some(&json!({"username": "ana", "avatar": "fotos/ana.png"})),
        );
        assert_eq!(
            (merged["username"].clone(), merged["avatar"].clone()),
            (json!("ana"), json!("fotos/ana.png"))
        );
        let alone = merge_legacy_profile(json!({"id": "u"}), None);
        assert_eq!(
            (alone["username"].clone(), alone["avatar"].clone()),
            (json!("lectora"), json!("images/avatar/avatar1.png"))
        );
    }

    #[test]
    fn decoration_marks_membership_ownership_counts_and_meetings() {
        let clubs = [
            json!({"id": 1, "owner_id": "yo", "current_book_id": "b1", "next_meeting_at": "viejo"}),
            json!({"id": 2, "owner_id": "otra"}),
        ];
        let memberships = [json!({"club_id": 2, "status": "active", "role": "member"})];
        let books = [json!({"id": "b1", "title": "Libro"})];
        let counts = [
            json!({"club_id": 1, "member_count": "3"}),
            json!({"club_id": 2, "member_count": -4}),
        ];
        let next = [json!({"club_id": 1, "next_meeting_at": "nuevo"})];
        let out = decorate(&clubs, &memberships, &books, &counts, Some(&next), "yo");
        assert_eq!(
            (
                out[0]["is_owner"].clone(),
                out[0]["is_member"].clone(),
                out[0]["member_count"].clone()
            ),
            (json!(true), json!(false), json!(3))
        );
        assert_eq!(out[0]["book"]["title"], "Libro");
        assert_eq!(out[0]["next_meeting_at"], "nuevo");
        assert_eq!(
            (
                out[1]["is_member"].clone(),
                out[1]["is_owner"].clone(),
                out[1]["member_count"].clone()
            ),
            (json!(true), json!(false), json!(0))
        );
        let kept = decorate(&clubs, &[], &[], &[], None, "nadie");
        assert_eq!(
            kept[0]["next_meeting_at"], "viejo",
            "si falla el recálculo se usa la cita guardada"
        );
    }
}
