//! Quitar libros de la biblioteca y guardar o borrar reseñas.
//!
//! Reproduce `removeCatalogUserBook` (`frontend/src/lib/catalogApi.js`) y
//! `saveBookReview` / `deleteBookReview` (`frontend/src/lib/bookReviewsApi.js`).
//! Todo va con el token de la sesión: RLS decide qué filas se pueden tocar y
//! cada fila nueva lleva el `legacy_id` de quien hace la petición.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::Response,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    ApiError, CatalogClient,
    library_writes::{clean_book_id, js_number, now_utc_iso, session},
    session::{Failure, delete_rows, get_json, private, send_json},
};

pub const ATMOSPHERE_KEYS: [&str; 6] = [
    "pace",
    "tension",
    "darkness",
    "warmth",
    "emotion",
    "immersion",
];
/// Claves de `VIBES` en `bookReviewsApi.js`.
pub const VIBES: [&str; 27] = [
    "addictive",
    "agile",
    "slow_burn",
    "unpredictable",
    "dense",
    "cozy",
    "emotional",
    "devastating",
    "funny",
    "nostalgic",
    "hopeful",
    "immersive",
    "dark",
    "unsettling",
    "dreamlike",
    "nocturnal",
    "luminous",
    "romantic",
    "tender",
    "romantic_tension",
    "spicy",
    "heartbreaking",
    "reflective",
    "inspiring",
    "philosophical",
    "disturbing",
    "revealing",
];
const RETURN: &str = "return=representation";
const MERGE: &str = "resolution=merge-duplicates,return=representation";

/// `String(value || "").trim()` de JavaScript.
fn clean_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => other.to_string().trim_matches('"').trim().to_owned(),
    }
}

/// `normalizeScore`: vacío → sin puntuación; si no, entero de 1 a 5.
pub fn normalize_score(value: Option<&Value>) -> Result<Option<i64>, Failure> {
    match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) if s.is_empty() => return Ok(None),
        _ => {}
    }
    let n = js_number(value);
    if n.fract() == 0.0 && (1.0..=5.0).contains(&n) {
        Ok(Some(n as i64))
    } else {
        Err(Failure::Invalid("La puntuación debe estar entre 1 y 5."))
    }
}

/// `cleanVibeList`: claves conocidas, sin repetir, como mucho 5.
pub fn clean_vibes(value: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in value.and_then(Value::as_array).into_iter().flatten() {
        let key = clean_text(Some(item));
        if VIBES.contains(&key.as_str()) && !out.contains(&key) {
            out.push(key);
        }
    }
    out.truncate(5);
    out
}

/// `cleanAtmosphereInput`: cada eje de 0 a 100, 50 por defecto. A diferencia
/// de la web, un valor no numérico cuenta como 50 en vez de enviarse vacío.
pub fn clean_atmosphere(value: Option<&Value>) -> Map<String, Value> {
    let object = value.and_then(Value::as_object);
    ATMOSPHERE_KEYS
        .iter()
        .map(|key| {
            let raw = object.and_then(|o| o.get(*key)).filter(|v| !v.is_null());
            let n = if raw.is_some() { js_number(raw) } else { 50.0 };
            let n = if n.is_finite() {
                n.round().clamp(0.0, 100.0)
            } else {
                50.0
            };
            ((*key).to_owned(), json!(n as i64))
        })
        .collect()
}

fn owned(book_id: &str, legacy_id: i64) -> [(&'static str, String); 2] {
    [
        ("legacy_user_id", format!("eq.{legacy_id}")),
        ("book_id", format!("eq.{book_id}")),
    ]
}

/// `DELETE /api/me/library/{book_id}`: quita el libro de tu biblioteca.
pub async fn remove_book(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(book_id): Path<String>,
) -> Result<Response, ApiError> {
    let book_id = clean_book_id(&book_id)?;
    let s = session(catalog, &headers).await?;
    delete_rows(
        &s.catalog,
        &s.token,
        "/rest/v1/user_books",
        &owned(&book_id, s.legacy_id),
    )
    .await?;
    Ok(private(json!({"ok": true, "book_id": book_id})))
}

/// `PUT /api/me/reviews/{book_id}`: guarda puntuación y, si no es solo
/// puntuación, reseña, sensaciones y atmósfera.
pub async fn save_review(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(book_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, ApiError> {
    let input = body
        .as_object()
        .ok_or(Failure::Invalid("Datos no válidos."))?;
    let book_id = clean_book_id(&book_id)?;
    let score = normalize_score(input.get("score"))?;
    let rating_only = match input.get("rating_only") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(_) => true,
    };
    let s = session(catalog, &headers).await?;

    if !rating_only {
        let rows: Vec<Value> = get_json(
            &s.catalog,
            &s.token,
            "/rest/v1/user_books",
            &[
                &[("select", "status,progress,finished_at".to_owned())][..],
                &owned(&book_id, s.legacy_id),
            ]
            .concat(),
        )
        .await?;
        let row = rows.first();
        let finished = row.is_some_and(|r| {
            r.get("status").and_then(Value::as_str) == Some("completed")
                || js_number(r.get("progress")) >= 100.0
                || r.get("finished_at")
                    .and_then(Value::as_str)
                    .is_some_and(|d| !d.is_empty())
        });
        if !finished {
            return Err(
                Failure::Forbidden("Podrás escribir una reseña cuando termines el libro.").into(),
            );
        }
    }

    let mut user_book = json!({"legacy_user_id": s.legacy_id, "book_id": book_id, "score": score});
    if !rating_only {
        let review = clean_text(input.get("review"));
        user_book["notes"] = if review.is_empty() {
            Value::Null
        } else {
            json!(review)
        };
    }
    let _: Value = send_json(
        &s.catalog,
        &s.token,
        reqwest::Method::POST,
        "/rest/v1/user_books",
        &[("on_conflict", "legacy_user_id,book_id".to_owned())],
        Some((&user_book, MERGE)),
    )
    .await?;

    if !rating_only {
        delete_rows(
            &s.catalog,
            &s.token,
            "/rest/v1/review_vibes",
            &owned(&book_id, s.legacy_id),
        )
        .await?;
        let vibes = clean_vibes(input.get("vibes"));
        if !vibes.is_empty() {
            let rows: Value = vibes
                .iter()
                .map(
                    |vibe| json!({"legacy_user_id": s.legacy_id, "book_id": book_id, "vibe": vibe}),
                )
                .collect();
            let _: Value = send_json(
                &s.catalog,
                &s.token,
                reqwest::Method::POST,
                "/rest/v1/review_vibes",
                &[],
                Some((&rows, RETURN)),
            )
            .await?;
        }
        let mut atmosphere = clean_atmosphere(input.get("atmosphere"));
        atmosphere.insert("legacy_user_id".into(), json!(s.legacy_id));
        atmosphere.insert("book_id".into(), json!(book_id));
        atmosphere.insert("updated_at".into(), json!(now_utc_iso()));
        let _: Value = send_json(
            &s.catalog,
            &s.token,
            reqwest::Method::POST,
            "/rest/v1/review_atmosphere",
            &[("on_conflict", "legacy_user_id,book_id".to_owned())],
            Some((&Value::Object(atmosphere), MERGE)),
        )
        .await?;
    }

    let message = if rating_only {
        "Tu puntuación se ha guardado."
    } else {
        "Tu reseña se ha guardado correctamente."
    };
    Ok(private(
        json!({"ok": true, "book_id": book_id, "message": message}),
    ))
}

#[derive(Deserialize)]
pub struct DeleteQuery {
    target: Option<String>,
}

/// `DELETE /api/me/reviews/{book_id}?target=rating|review|all`.
pub async fn delete_review(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(book_id): Path<String>,
    Query(query): Query<DeleteQuery>,
) -> Result<Response, ApiError> {
    let book_id = clean_book_id(&book_id)?;
    let target = query
        .target
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or("all");
    if !["rating", "review", "all"].contains(&target) {
        return Err(Failure::Invalid("No se indicó qué parte de la opinión borrar.").into());
    }
    let s = session(catalog, &headers).await?;
    let (review, rating) = (target != "rating", target != "review");
    if review {
        delete_rows(
            &s.catalog,
            &s.token,
            "/rest/v1/review_vibes",
            &owned(&book_id, s.legacy_id),
        )
        .await?;
        delete_rows(
            &s.catalog,
            &s.token,
            "/rest/v1/review_atmosphere",
            &owned(&book_id, s.legacy_id),
        )
        .await?;
    }
    let mut patch = Map::new();
    if rating {
        patch.insert("score".into(), Value::Null);
    }
    if review {
        patch.insert("notes".into(), Value::Null);
    }
    let _: Value = send_json(
        &s.catalog,
        &s.token,
        reqwest::Method::PATCH,
        "/rest/v1/user_books",
        &owned(&book_id, s.legacy_id),
        Some((&Value::Object(patch), RETURN)),
    )
    .await?;
    let message = match target {
        "rating" => "Tu puntuación se ha borrado.",
        "review" => "Tu reseña se ha borrado.",
        _ => "Tu opinión se ha borrado.",
    };
    Ok(private(
        json!({"ok": true, "book_id": book_id, "message": message}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_follow_normalize_score() {
        assert_eq!(normalize_score(None).ok(), Some(None));
        assert_eq!(normalize_score(Some(&json!(""))).ok(), Some(None));
        assert_eq!(normalize_score(Some(&json!("4"))).ok(), Some(Some(4)));
        for bad in [json!(0), json!(6), json!(3.5), json!("x"), json!([])] {
            assert!(normalize_score(Some(&bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn vibes_are_known_unique_and_capped() {
        let input = json!([
            " cozy",
            "cozy",
            "inventada",
            7,
            "dark",
            "funny",
            "agile",
            "dense",
            "spicy"
        ]);
        assert_eq!(
            clean_vibes(Some(&input)),
            ["cozy", "dark", "funny", "agile", "dense"]
        );
        assert!(clean_vibes(Some(&json!("cozy"))).is_empty());
    }

    #[test]
    fn atmosphere_is_clamped_with_defaults() {
        let a = clean_atmosphere(Some(
            &json!({"pace": 120, "tension": -4, "darkness": "33.6", "warmth": "x", "emotion": null}),
        ));
        assert_eq!(
            Value::Object(a),
            json!({"pace":100,"tension":0,"darkness":34,"warmth":50,"emotion":50,"immersion":50})
        );
        assert_eq!(clean_atmosphere(None)["pace"], 50);
    }
}
