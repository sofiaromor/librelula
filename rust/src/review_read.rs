//! Lectura de las reseñas de un libro, como `getBookReviews`
//! (`frontend/src/lib/bookReviewsApi.js`).
//!
//! La sesión es opcional: sin `Authorization` se consulta como visitante con la
//! clave publicable; con ella, se reenvía el token y se marca la reseña propia.
//! En ambos casos RLS decide qué filas se ven. Un `Authorization` presente pero
//! mal formado se rechaza con 401 en vez de tratarse como visitante.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, header},
    response::Response,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

use crate::{
    ApiError, CatalogClient,
    library_writes::{clean_book_id, js_number},
    reviews::ATMOSPHERE_KEYS,
    session::{Failure, bearer_token, current_profile, get_json_as, private, unconfigured},
};

/// `VIBES` de la web: clave, etiqueta, descripción y categoría.
pub const VIBE_INFO: [(&str, &str, &str, &str); 27] = [
    ("addictive", "Adictivo", "No puedes dejarlo", "rhythm"),
    ("agile", "Ágil", "Se lee con facilidad", "rhythm"),
    ("slow_burn", "Pausado", "Se disfruta sin prisas", "rhythm"),
    (
        "unpredictable",
        "Impredecible",
        "Sorprende continuamente",
        "rhythm",
    ),
    ("dense", "Denso", "Pide atención y tiempo", "rhythm"),
    ("cozy", "Acogedor", "Como una manta cálida", "emotion"),
    ("emotional", "Emotivo", "Deja huella", "emotion"),
    ("devastating", "Devastador", "Rompe por dentro", "emotion"),
    ("funny", "Divertido", "Te hace sonreír", "emotion"),
    (
        "nostalgic",
        "Nostálgico",
        "Deja una dulce melancolía",
        "emotion",
    ),
    ("hopeful", "Esperanzador", "Terminas con luz", "emotion"),
    ("immersive", "Inmersivo", "Te lleva a otro mundo", "setting"),
    ("dark", "Oscuro", "Tiene un tono sombrío", "setting"),
    (
        "unsettling",
        "Inquietante",
        "Produce desasosiego",
        "setting",
    ),
    ("dreamlike", "Onírico", "Parece un sueño", "setting"),
    (
        "nocturnal",
        "Nocturno",
        "Ideal para leer de noche",
        "setting",
    ),
    ("luminous", "Luminoso", "Transmite ligereza", "setting"),
    (
        "romantic",
        "Romántico",
        "El amor es importante",
        "relationships",
    ),
    (
        "tender",
        "Tierno",
        "Vínculos dulces y cuidados",
        "relationships",
    ),
    (
        "romantic_tension",
        "Tensión romántica",
        "Miradas, espera y deseo",
        "relationships",
    ),
    (
        "spicy",
        "Picante",
        "Química intensa o explícita",
        "relationships",
    ),
    (
        "heartbreaking",
        "Desgarrador",
        "Relaciones que duelen",
        "relationships",
    ),
    ("reflective", "Reflexivo", "Invita a pensar", "impact"),
    (
        "inspiring",
        "Inspirador",
        "Despierta ganas de actuar",
        "impact",
    ),
    (
        "philosophical",
        "Filosófico",
        "Plantea grandes preguntas",
        "impact",
    ),
    (
        "disturbing",
        "Perturbador",
        "Sigue rondando la cabeza",
        "impact",
    ),
    (
        "revealing",
        "Revelador",
        "Cambia alguna perspectiva",
        "impact",
    ),
];
const DEFAULT_VIBES: [&str; 4] = ["immersive", "agile", "emotional", "reflective"];
const ATMOSPHERE_OPTIONS: [(&str, &str, &str, &str); 6] = [
    ("pace", "Ritmo", "Contemplativo", "Vertiginoso"),
    ("tension", "Tensión", "Sereno", "Intenso"),
    ("darkness", "Oscuridad", "Luminoso", "Sombrío"),
    ("warmth", "Calidez", "Frío", "Acogedor"),
    ("emotion", "Emoción", "Contenido", "Desbordante"),
    ("immersion", "Inmersión", "Distante", "Envolvente"),
];
const MAX_REVIEWS: usize = 100;

fn vibe(key: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    VIBE_INFO.iter().find(|v| v.0 == key)
}

fn vibe_row(key: &str, count: usize, source: &str) -> Option<Value> {
    vibe(key).map(|(key, label, description, category)| {
        json!({"key": key, "label": label, "description": description, "category": category,
               "count": count, "source": source})
    })
}

/// `Number(x)` aplicado a un identificador, como entero.
fn loose_id(value: Option<&Value>) -> Option<i64> {
    let n = js_number(value);
    (n.is_finite() && n.fract() == 0.0 && value.is_some_and(|v| !v.is_null())).then_some(n as i64)
}

/// `validScore`: entero de 1 a 5 o `None`.
pub fn valid_score(value: Option<&Value>) -> Option<i64> {
    let n = js_number(value);
    (n.fract() == 0.0 && (1.0..=5.0).contains(&n)).then_some(n as i64)
}

fn clean(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned()
}

fn non_empty(row: &Value, key: &str) -> Value {
    match row.get(key) {
        Some(Value::String(s)) if !s.is_empty() => json!(s),
        _ => Value::Null,
    }
}

fn default_atmosphere() -> Value {
    Value::Object(
        ATMOSPHERE_KEYS
            .iter()
            .map(|k| ((*k).to_owned(), json!(50)))
            .collect(),
    )
}

/// `atmosphereValues`: cada eje redondeado de 0 a 100 (50 si falta o no es número).
fn atmosphere_values(row: &Value) -> Value {
    let map: Map<String, Value> = ATMOSPHERE_KEYS
        .iter()
        .map(|key| {
            let raw = row.get(*key).filter(|v| !v.is_null());
            let n = if raw.is_some() { js_number(raw) } else { 50.0 };
            let n = if n.is_finite() {
                n.round().clamp(0.0, 100.0)
            } else {
                50.0
            };
            ((*key).to_owned(), json!(n as i64))
        })
        .collect();
    Value::Object(map)
}

fn average_atmosphere(rows: &[Value]) -> Value {
    if rows.is_empty() {
        return default_atmosphere();
    }
    let mut average = Map::new();
    for key in ATMOSPHERE_KEYS {
        let total: f64 = rows
            .iter()
            .map(|row| {
                let raw = row.get(key).filter(|v| !v.is_null());
                let n = if raw.is_some() { js_number(raw) } else { 50.0 };
                if n.is_finite() { n } else { 50.0 }
            })
            .sum();
        average.insert(key.to_owned(), json!((total / rows.len() as f64).round()));
    }
    atmosphere_values(&Value::Object(average))
}

/// Todo el cálculo de `getBookReviews` a partir de las filas ya leídas.
pub fn build_reviews(
    me: Option<i64>,
    user_books: &[Value],
    vibes: &[Value],
    atmosphere: &[Value],
    users: &[Value],
    profiles: &[Value],
) -> Value {
    let is_mine = |row: &Value| me.is_some() && loose_id(row.get("legacy_user_id")) == me;
    let scores: Vec<i64> = user_books
        .iter()
        .filter_map(|r| valid_score(r.get("score")))
        .collect();
    let total_reviews = user_books
        .iter()
        .filter(|r| !clean(r.get("notes")).is_empty())
        .count();
    let mut distribution = BTreeMap::from([(1, 0), (2, 0), (3, 0), (4, 0), (5, 0)]);
    for score in &scores {
        *distribution.entry(*score).or_default() += 1;
    }

    let users: HashMap<String, &Value> = users
        .iter()
        .filter_map(|u| loose_id(u.get("legacy_id")).map(|id| (id.to_string(), u)))
        .collect();
    let profiles: HashMap<String, String> = profiles
        .iter()
        .filter_map(|p| {
            let id = p.get("id")?.as_str()?;
            let uuid = id.len() == 36
                && id.bytes().enumerate().all(|(i, b)| {
                    matches!(i, 8 | 13 | 18 | 23) == (b == b'-')
                        && (b == b'-' || b.is_ascii_hexdigit())
                });
            if !uuid {
                return None;
            }
            Some((loose_id(p.get("legacy_id"))?.to_string(), id.to_owned()))
        })
        .collect();

    let mut listed: Vec<&Value> = user_books
        .iter()
        .filter(|r| valid_score(r.get("score")).is_some() || !clean(r.get("notes")).is_empty())
        .collect();
    let date = |r: &Value| {
        [r.get("finished_at"), r.get("started_at")]
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .to_owned()
    };
    listed.sort_by(|a, b| {
        is_mine(b)
            .cmp(&is_mine(a))
            .then_with(|| date(b).cmp(&date(a)))
            .then_with(|| {
                loose_id(b.get("id"))
                    .unwrap_or(0)
                    .cmp(&loose_id(a.get("id")).unwrap_or(0))
            })
    });
    let reviews: Vec<Value> = listed
        .into_iter()
        .take(MAX_REVIEWS)
        .map(|row| {
            let key = loose_id(row.get("legacy_user_id"))
                .map(|id| id.to_string())
                .unwrap_or_default();
            let user = users.get(&key);
            let username = user
                .and_then(|u| u.get("username"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("Lectora");
            let avatar = user.map(|u| clean(u.get("avatar"))).unwrap_or_default();
            let avatar = if avatar.is_empty() || avatar == "default.jpg" {
                "images/avatar/avatar1.png".to_owned()
            } else {
                avatar
            };
            json!({
                "user_id": row.get("legacy_user_id").cloned().unwrap_or(Value::Null),
                "profile_id": profiles.get(&key),
                "username": username,
                "avatar": avatar,
                "score": valid_score(row.get("score")),
                "review": clean(row.get("notes")),
                "started_at": non_empty(row, "started_at"),
                "finished_at": non_empty(row, "finished_at"),
                "is_mine": is_mine(row),
            })
        })
        .collect();

    let my_row = user_books.iter().find(|r| is_mine(r));
    let my_vibes: Vec<&str> = vibes
        .iter()
        .filter(|r| is_mine(r))
        .filter_map(|r| r.get("vibe").and_then(Value::as_str))
        .filter(|v| vibe(v).is_some())
        .collect();
    let my_atmosphere = atmosphere.iter().find(|r| is_mine(r));
    let my_score = my_row.and_then(|r| valid_score(r.get("score")));
    let my_text = my_row.map(|r| clean(r.get("notes"))).unwrap_or_default();
    let my_review = match me {
        Some(id)
            if id != 0
                && (my_score.is_some()
                    || !my_text.is_empty()
                    || !my_vibes.is_empty()
                    || my_atmosphere.is_some()) =>
        {
            json!({
                "user_id": id,
                "score": my_score,
                "review": my_text,
                "started_at": my_row.map(|r| non_empty(r, "started_at")).unwrap_or(Value::Null),
                "finished_at": my_row.map(|r| non_empty(r, "finished_at")).unwrap_or(Value::Null),
                "vibes": my_vibes,
                "atmosphere": my_atmosphere.map(atmosphere_values),
                "is_mine": true,
            })
        }
        _ => Value::Null,
    };

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for key in vibes
        .iter()
        .filter_map(|r| r.get("vibe").and_then(Value::as_str))
    {
        if vibe(key).is_some() {
            *counts.entry(key).or_default() += 1;
        }
    }
    let insight_vibes: Vec<Value> = if counts.is_empty() {
        DEFAULT_VIBES
            .iter()
            .filter_map(|k| vibe_row(k, 0, "synopsis"))
            .collect()
    } else {
        let mut ranked: Vec<(&str, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        ranked
            .into_iter()
            .take(4)
            .filter_map(|(k, n)| vibe_row(k, n, "community"))
            .collect()
    };
    let participants = atmosphere.len();
    let avg_rating = (!scores.is_empty())
        .then(|| (scores.iter().sum::<i64>() as f64 / scores.len() as f64 * 10.0).round() / 10.0);

    json!({
        "authenticated": me.is_some(),
        "summary": {
            "avg_rating": avg_rating,
            "total_ratings": scores.len(),
            "total_reviews": total_reviews,
            "distribution": distribution.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<Map<_, _>>(),
        },
        "my_review": my_review,
        "reviews": reviews,
        "insights": {
            "source": if participants > 0 { "community" } else { "synopsis" },
            "participant_count": participants,
            "vibes": insight_vibes,
            "atmosphere": if participants > 0 { average_atmosphere(atmosphere) } else { default_atmosphere() },
        },
        "suggestions": {"source": "synopsis", "vibes": DEFAULT_VIBES, "atmosphere": default_atmosphere()},
        "options": {
            "vibes": VIBE_INFO.iter().map(|(key, label, description, category)| json!({
                "key": key, "label": label, "description": description, "category": category,
            })).collect::<Vec<_>>(),
            "atmosphere": ATMOSPHERE_OPTIONS.iter().map(|(key, label, left, right)| json!({
                "key": key, "label": label, "left": left, "right": right,
            })).collect::<Vec<_>>(),
        },
    })
}

#[derive(Deserialize)]
struct Id {
    #[allow(dead_code)]
    id: Value,
}

/// `GET /api/books/{book_id}/reviews`.
pub async fn book_reviews(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(book_id): Path<String>,
) -> Result<Response, ApiError> {
    let book_id = clean_book_id(&book_id)?;
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = match headers.get(header::AUTHORIZATION) {
        None => None,
        Some(_) => Some(bearer_token(&headers).ok_or(Failure::Unauthorized)?),
    };
    let me = match token {
        Some(token) => current_profile(&catalog, token)
            .await?
            .and_then(|p| loose_id(p.get("legacy_id"))),
        None => None,
    };
    let by_book = |select: &str| {
        vec![
            ("select", select.to_owned()),
            ("book_id", format!("eq.{book_id}")),
        ]
    };

    let books: Vec<Id> = get_json_as(
        &catalog,
        token,
        "/rest/v1/books",
        &[("select", "id".to_owned()), ("id", format!("eq.{book_id}"))],
    )
    .await?;
    if books.is_empty() {
        return Err(Failure::NotFound("El libro no existe.").into());
    }
    let user_books: Vec<Value> = get_json_as(
        &catalog,
        token,
        "/rest/v1/user_books",
        &by_book("id,legacy_user_id,score,notes,started_at,finished_at"),
    )
    .await?;
    let vibes: Vec<Value> = get_json_as(
        &catalog,
        token,
        "/rest/v1/review_vibes",
        &by_book("legacy_user_id,vibe"),
    )
    .await?;
    let atmosphere: Vec<Value> = get_json_as(
        &catalog,
        token,
        "/rest/v1/review_atmosphere",
        &by_book("legacy_user_id,pace,tension,darkness,warmth,emotion,immersion"),
    )
    .await?;

    let mut ids: Vec<i64> = user_books
        .iter()
        .filter_map(|r| loose_id(r.get("legacy_user_id")))
        .filter(|id| *id != 0)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let (users, profiles): (Vec<Value>, Vec<Value>) = if ids.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let list = format!(
            "in.({})",
            ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let users = get_json_as(
            &catalog,
            token,
            "/rest/v1/legacy_users",
            &[
                ("select", "legacy_id,username,avatar".to_owned()),
                ("legacy_id", list.clone()),
            ],
        )
        .await?;
        // Como la web: si los perfiles no se pueden leer, las reseñas siguen sin enlace.
        let profiles = get_json_as(
            &catalog,
            token,
            "/rest/v1/profiles",
            &[("select", "id,legacy_id".to_owned()), ("legacy_id", list)],
        )
        .await
        .unwrap_or_default();
        (users, profiles)
    };

    let body = build_reviews(me, &user_books, &vibes, &atmosphere, &users, &profiles);
    Ok(private(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_order_and_my_review_follow_the_web() {
        let books = [
            json!({"id": 1, "legacy_user_id": 7, "score": 4, "notes": " Bien ", "finished_at": "2026-01-01"}),
            json!({"id": 2, "legacy_user_id": 8, "score": "5", "notes": "", "finished_at": "2026-06-01"}),
            json!({"id": 3, "legacy_user_id": 9, "score": 2.5, "notes": null}),
            json!({"id": 4, "legacy_user_id": 10, "score": 3, "notes": "Hola", "started_at": "2026-06-01"}),
        ];
        let vibes = [
            json!({"legacy_user_id": 7, "vibe": "cozy"}),
            json!({"legacy_user_id": 8, "vibe": "cozy"}),
            json!({"legacy_user_id": 8, "vibe": "dark"}),
            json!({"legacy_user_id": 7, "vibe": "inventada"}),
        ];
        let atmosphere = [
            json!({"legacy_user_id": 7, "pace": 80, "tension": 21}),
            json!({"legacy_user_id": 8, "pace": 41, "tension": 20}),
        ];
        let users = [json!({"legacy_id": 7, "username": "ana", "avatar": "default.jpg"})];
        let profiles = [
            json!({"id": "11111111-1111-4111-8111-111111111111", "legacy_id": 7}),
            json!({"id": "no-es-uuid", "legacy_id": 8}),
        ];
        let out = build_reviews(Some(7), &books, &vibes, &atmosphere, &users, &profiles);

        assert_eq!(
            out["summary"],
            json!({"avg_rating": 4.0, "total_ratings": 3, "total_reviews": 2,
            "distribution": {"1": 0, "2": 0, "3": 1, "4": 1, "5": 1}})
        );
        let order: Vec<i64> = out["reviews"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["user_id"].as_i64().unwrap())
            .collect();
        assert_eq!(
            order,
            [7, 10, 8],
            "la propia primero; luego por fecha y, si empatan, por id"
        );
        let first = &out["reviews"][0];
        assert_eq!(
            (
                first["username"].clone(),
                first["avatar"].clone(),
                first["review"].clone()
            ),
            (
                json!("ana"),
                json!("images/avatar/avatar1.png"),
                json!("Bien")
            )
        );
        assert_eq!(first["profile_id"], "11111111-1111-4111-8111-111111111111");
        assert_eq!(
            out["reviews"][2]["profile_id"],
            Value::Null,
            "un id que no es UUID no se enlaza"
        );
        assert_eq!(out["reviews"][2]["username"], "Lectora");

        let mine = &out["my_review"];
        assert_eq!(mine["vibes"], json!(["cozy"]));
        assert_eq!(mine["atmosphere"]["pace"], 80);
        assert_eq!(out["insights"]["source"], "community");
        assert_eq!(out["insights"]["vibes"][0]["key"], "cozy");
        assert_eq!(out["insights"]["vibes"][0]["count"], 2);
        assert_eq!(out["insights"]["atmosphere"]["pace"], 61);
        assert_eq!(out["insights"]["atmosphere"]["tension"], 21);
        assert_eq!(out["options"]["vibes"].as_array().unwrap().len(), 27);
    }

    #[test]
    fn visitors_get_defaults_and_no_personal_review() {
        let out = build_reviews(None, &[], &[], &[], &[], &[]);
        assert_eq!(out["authenticated"], false);
        assert_eq!(out["my_review"], Value::Null);
        assert_eq!(out["summary"]["avg_rating"], Value::Null);
        assert_eq!(out["insights"]["source"], "synopsis");
        let keys: Vec<&str> = out["insights"]["vibes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, DEFAULT_VIBES);
        assert_eq!(out["insights"]["atmosphere"], default_atmosphere());
    }
}
