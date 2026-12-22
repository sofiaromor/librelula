//! Ficha del libro, sagas, descubrimiento y autores.
//!
//! Lo público funciona sin sesión (solo clave publicable); con sesión se reenvía
//! su token y RLS decide. Los libros se filtran siempre por `approved`, igual que
//! la web. Las fechas «de hoy» las manda el navegador (dependen de su zona).

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post, put},
};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

use crate::{
    ApiError, CatalogClient, api_error,
    club_writes::send,
    clubs_hub::{in_list, key, unique},
    library_writes::js_number,
    session::{
        Failure, bearer_token, current_profile, delete_rows, get_json, get_json_as, private,
        safe_uuid, send_json, unconfigured,
    },
};

const SAGA_FIELDS: &str = "id,title,author,cover,pages,genre,year,saga_name,saga_number,saga_key";
const DISCOVERY_FIELDS: &str = "id,title,author,synopsis,cover,genre,year,pages,publisher,language,isbn,saga_name,saga_number,saga_key,hero_color,review_status,created_at";
const AUTHOR_FIELDS: &str = "id,title,author,synopsis,cover,genre,year,pages,publisher,language,isbn,saga_name,saga_number,saga_key,hero_color";
const USER_BOOK_FIELDS: &str = "book_id,status,progress,score,notes,started_at,finished_at,read_count,paused_at,dropped_at,progress_mode,total_minutes,minutes_read,total_chapters,current_chapter";
const VISUAL_FIELDS: &str = "edition_id,product_image_url,image_gallery,front_quad,fore_edge_quad";
const MAX_SAGA_TERMS: usize = 24;
const MAX_NAME: usize = 300;
const MAX_IDS: usize = 100;

pub(crate) fn routes() -> Router<Option<CatalogClient>> {
    Router::new()
        .route("/api/explore/sagas", get(sagas))
        .route("/api/explore/discovery", get(discovery))
        .route("/api/explore/release-alerts", get(release_alerts))
        .route(
            "/api/explore/release-alerts/{edition_id}",
            put(set_release_alert),
        )
        .route("/api/explore/user-books", get(user_books))
        .route("/api/explore/authors", get(author))
        .route("/api/explore/visuals", post(visuals))
}

type Params = Query<Vec<(String, String)>>;

fn param<'a>(params: &'a [(String, String)], name: &str) -> &'a str {
    params
        .iter()
        .find(|(k, _)| k == name)
        .map_or("", |(_, v)| v.as_str())
}

fn server_error(message: &str) -> ApiError {
    api_error(StatusCode::INTERNAL_SERVER_ERROR, message)
}

/// Fila con `id` utilizable, como `row?.id` en la web.
fn has_id(row: &Value) -> bool {
    truthy(row.get("id"))
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `String(value || "")`.
fn string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| string(Some(v)))
            .collect::<Vec<_>>()
            .join(","),
        Some(v) if truthy(Some(v)) => v.to_string(),
        _ => String::new(),
    }
}

fn escape_ilike(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

// ---------------------------------------------------------------- Sagas

/// Las claves y los nombres candidatos los calcula la web (`sagaIdentity.js`).
async fn sagas(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Query(params): Params,
) -> Result<Response, ApiError> {
    let values = |name: &str| -> Vec<String> {
        unique(
            params
                .iter()
                .filter(|(k, v)| k == name && !v.is_empty())
                .map(|(_, v)| Some(v.clone())),
        )
    };
    let (keys, names) = (values("key"), values("name"));
    let invalid = keys.len() > MAX_SAGA_TERMS
        || names.len() > MAX_SAGA_TERMS
        || keys
            .iter()
            .chain(&names)
            .any(|v| v.chars().count() > MAX_NAME || v.chars().any(char::is_control));
    if invalid {
        return Err(Failure::Invalid("La saga no es válida.").into());
    }
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers).map(str::to_owned);

    let mut filters: Vec<(&str, String)> = Vec::new();
    if !keys.is_empty() {
        filters.push(("saga_key", in_list(&keys)));
    }
    for name in &names {
        filters.push(("saga_name", format!("ilike.{}", escape_ilike(name))));
    }

    let mut tasks = tokio::task::JoinSet::new();
    for (index, (column, filter)) in filters.into_iter().enumerate() {
        let (catalog, token) = (catalog.clone(), token.clone());
        tasks.spawn(async move {
            let query = [
                ("select", SAGA_FIELDS.to_owned()),
                ("review_status", "eq.approved".to_owned()),
                ("order", "saga_number.asc.nullslast,title.asc".to_owned()),
                ("limit", "200".to_owned()),
                (column, filter),
            ];
            let rows: Result<Vec<Value>, Failure> =
                get_json_as(&catalog, token.as_deref(), "/rest/v1/books", &query).await;
            (index, rows.ok())
        });
    }
    let mut results = tasks.join_all().await;
    results.sort_by_key(|(index, _)| *index);
    if !results.is_empty() && results.iter().all(|(_, rows)| rows.is_none()) {
        return Err(server_error(
            "No se pudieron cargar los libros de esta saga.",
        ));
    }

    // Como el `Map` de la web: orden de primera aparición y última fila gana.
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, Value> = HashMap::new();
    for book in results.into_iter().filter_map(|(_, rows)| rows).flatten() {
        if let Some(id) = key(book.get("id"))
            && by_id.insert(id.clone(), book).is_none()
        {
            order.push(id);
        }
    }
    let books: Vec<Value> = order.iter().filter_map(|id| by_id.remove(id)).collect();
    Ok(private(json!({"ok": true, "books": books})))
}

// ---------------------------------------------------------------- Fechas

/// `YYYY-MM-DD` con el mismo desbordamiento de días que `new Date` (31/02 → marzo).
fn calendar_date(year: &str, month: &str, day: &str) -> Option<String> {
    let number = |s: &str, len: usize| {
        (s.len() == len && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let (mut y, mut m, mut d) = (number(year, 4)?, number(month, 2)?, number(day, 2)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if d > days {
        d -= days;
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Fecha de publicación: `YYYY-MM-DD` o `DD/MM/YYYY` (con `dashes`, también `-`).
fn release_date(value: Option<&Value>, dashes: bool) -> Option<String> {
    let clean = string(value);
    let clean = clean.trim();
    if !clean.is_ascii() || clean.len() != 10 {
        return None;
    }
    let separator = |i: usize| {
        let b = clean.as_bytes()[i];
        b == b'/' || (dashes && b == b'-')
    };
    if separator(2) && separator(5) {
        return calendar_date(&clean[6..], &clean[3..5], &clean[..2]);
    }
    if &clean[4..5] == "-" && &clean[7..8] == "-" {
        return calendar_date(&clean[..4], &clean[5..7], &clean[8..]);
    }
    None
}

fn valid_today(value: &str) -> bool {
    value.len() == 10
        && value
            .split('-')
            .map(str::len)
            .collect::<Vec<_>>()
            .as_slice()
            == [4, 2, 2]
        && value.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// Instante UTC como el de `toISOString()`.
fn iso_instant(value: &str) -> bool {
    value.is_ascii()
        && (20..=24).contains(&value.len())
        && value.ends_with('Z')
        && value.as_bytes()[10] == b'T'
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'.' | b'T' | b'Z'))
}

/// Ediciones futuras, de la más cercana a la más lejana (orden estable).
fn future_editions(rows: Vec<Value>, today: &str, dashes: bool) -> Vec<(String, Value)> {
    let mut future: Vec<(String, Value)> = rows
        .into_iter()
        .filter_map(|edition| {
            let date = release_date(edition.get("publication_date"), dashes)?;
            (date.as_str() >= today).then_some((date, edition))
        })
        .collect();
    future.sort_by(|a, b| a.0.cmp(&b.0));
    future
}

fn set(row: &mut Value, field: &str, value: Value) {
    if let Some(object) = row.as_object_mut() {
        object.insert(field.to_owned(), value);
    }
}

fn copy(row: &mut Value, field: &str, from: &Value, source: &str) {
    set(row, field, from.get(source).cloned().unwrap_or(Value::Null));
}

// ---------------------------------------------------------------- Descubrimiento

async fn books_where(
    catalog: &CatalogClient,
    token: Option<&str>,
    extra: &[(&str, String)],
) -> Result<Vec<Value>, Failure> {
    let mut query = vec![
        ("select", DISCOVERY_FIELDS.to_owned()),
        ("review_status", "eq.approved".to_owned()),
    ];
    query.extend_from_slice(extra);
    let rows: Vec<Value> = get_json_as(catalog, token, "/rest/v1/books", &query).await?;
    Ok(rows.into_iter().filter(has_id).collect())
}

async fn approved_books(
    catalog: &CatalogClient,
    token: Option<&str>,
    ids: &[String],
) -> Result<Vec<Value>, Failure> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    books_where(catalog, token, &[("id", in_list(ids))]).await
}

fn by_id(books: Vec<Value>) -> HashMap<String, Value> {
    books
        .into_iter()
        .filter_map(|book| Some((key(book.get("id"))?, book)))
        .collect()
}

/// `legacy_id` de la sesión; `None` sin sesión o sin perfil enlazado.
async fn legacy_id(catalog: &CatalogClient, token: Option<&str>) -> Result<Option<i64>, Failure> {
    let Some(token) = token else { return Ok(None) };
    Ok(current_profile(catalog, token)
        .await?
        .as_ref()
        .and_then(|p| p.get("legacy_id"))
        .and_then(Value::as_i64)
        .filter(|id| *id != 0))
}

/// `genreValues` de la web.
fn genres(value: Option<&Value>) -> Vec<String> {
    let text = string(value);
    let text = text.strip_prefix('[').unwrap_or(&text);
    let text = text.strip_suffix(']').unwrap_or(text);
    let parts: Vec<&str> = text.split([',', '|']).collect();
    let last = parts.len() - 1;
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let part = if i > 0 { part.trim_start() } else { part };
            let part = if i < last { part.trim_end() } else { part };
            let part = part.strip_prefix(['\'', '"']).unwrap_or(part);
            part.strip_suffix(['\'', '"'])
                .unwrap_or(part)
                .trim()
                .to_owned()
        })
        .filter(|part| !part.is_empty())
        .collect()
}

fn normalized(value: &str) -> String {
    value.trim().to_lowercase()
}

/// Puntuación y motivo de cada candidato, como `getCatalogRecommendations`.
fn rank(
    liked: &[Value],
    candidates: Vec<Value>,
    taxonomy: &HashMap<String, Vec<String>>,
) -> Vec<Value> {
    let mut liked_genres: HashMap<String, i64> = HashMap::new();
    let mut liked_values: HashMap<&str, i64> = HashMap::new();
    let mut authors: HashSet<String> = HashSet::new();
    let tags = |book: &Value| key(book.get("id")).and_then(|id| taxonomy.get(&id));
    for book in liked {
        authors.insert(normalized(&string(book.get("author"))));
        for genre in genres(book.get("genre")) {
            *liked_genres.entry(normalized(&genre)).or_default() += 1;
        }
        for value in tags(book).into_iter().flatten() {
            *liked_values.entry(value.as_str()).or_default() += 1;
        }
    }

    let mut ranked: Vec<(i64, String, Value)> = candidates
        .into_iter()
        .filter_map(|mut book| {
            let mut score = 0;
            let (mut genre_hit, mut value_hit) = (None, None);
            for genre in genres(book.get("genre")) {
                if let Some(weight) = liked_genres.get(&normalized(&genre)) {
                    score += 5 + (*weight).min(3);
                    genre_hit.get_or_insert(genre);
                }
            }
            for value in tags(&book).into_iter().flatten() {
                if let Some(weight) = liked_values.get(value.as_str()) {
                    score += 3 + (*weight).min(2);
                    if !value.is_empty() {
                        value_hit.get_or_insert_with(|| value.clone());
                    }
                }
            }
            let same_author = authors.contains(&normalized(&string(book.get("author"))));
            if same_author {
                score += 6;
            }
            if score == 0 {
                return None;
            }
            let reason = match (same_author, value_hit, genre_hit) {
                (true, _, _) => format!(
                    "Más de {}",
                    book.get("author").and_then(Value::as_str).unwrap_or("null")
                ),
                (_, Some(value), _) => format!("Por la vibra «{value}»"),
                (_, _, Some(genre)) => format!("Porque disfrutas {genre}"),
                _ => "Encaja con tus lecturas mejor valoradas".to_owned(),
            };
            set(&mut book, "recommendation_score", json!(score));
            set(&mut book, "recommendation_reason", json!(reason));
            Some((score, string(book.get("created_at")), book))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    ranked
        .into_iter()
        .take(4)
        .map(|(_, _, book)| book)
        .collect()
}

/// `(recomendaciones, con sesión)`.
async fn recommendations(
    catalog: &CatalogClient,
    token: Option<&str>,
) -> Result<(Vec<Value>, bool), Failure> {
    let (Some(token), Some(legacy)) = (token, legacy_id(catalog, token).await?) else {
        return Ok((Vec::new(), false));
    };
    let rows: Vec<Value> = get_json(
        catalog,
        token,
        "/rest/v1/user_books",
        &[
            ("select", "book_id,score,status".to_owned()),
            ("legacy_user_id", format!("eq.{legacy}")),
        ],
    )
    .await?;
    let owned: HashSet<String> = rows.iter().filter_map(|r| key(r.get("book_id"))).collect();
    let score = |row: &Value| {
        let n = js_number(row.get("score"));
        if n.is_nan() { 0.0 } else { n }
    };
    let mut best: Vec<&Value> = rows.iter().filter(|r| score(r) >= 4.0).collect();
    best.sort_by(|a, b| score(b).total_cmp(&score(a)));
    let mut liked_ids = unique(best.iter().map(|r| key(r.get("book_id"))));
    liked_ids.truncate(30);
    if liked_ids.is_empty() {
        return Ok((Vec::new(), true));
    }

    let latest = [
        ("order", "created_at.desc".to_owned()),
        ("limit", "180".to_owned()),
    ];
    let (liked, candidates) = tokio::join!(
        approved_books(catalog, Some(token), &liked_ids),
        books_where(catalog, Some(token), &latest),
    );
    let liked = liked?;
    let candidates: Vec<Value> = candidates?
        .into_iter()
        .filter(|book| key(book.get("id")).is_none_or(|id| !owned.contains(&id)))
        .collect();
    let ids = unique(
        liked
            .iter()
            .chain(&candidates)
            .map(|book| key(book.get("id"))),
    );

    let mut taxonomy: HashMap<String, Vec<String>> = HashMap::new();
    if !ids.is_empty() {
        // Si la taxonomía falla se puntúa sin ella, como en la web.
        let rows: Vec<Value> = get_json(
            catalog,
            token,
            "/rest/v1/book_taxonomy",
            &[
                ("select", "book_id,kind,value".to_owned()),
                ("book_id", in_list(&ids)),
            ],
        )
        .await
        .unwrap_or_default();
        for row in &rows {
            taxonomy
                .entry(string(row.get("book_id")))
                .or_default()
                .push(normalized(&string(row.get("value"))));
        }
    }
    Ok((rank(&liked, candidates, &taxonomy), true))
}

async fn weekly_books(
    catalog: &CatalogClient,
    token: Option<&str>,
    week_ago: &str,
    latest: &[Value],
) -> Vec<Value> {
    // Si las reseñas fallan, el escaparate se rellena con lo último.
    let reviews: Vec<Value> = get_json_as(
        catalog,
        token,
        "/rest/v1/book_reviews",
        &[
            ("select", "book_id,rating,created_at".to_owned()),
            ("created_at", format!("gte.{week_ago}")),
            ("limit", "1000".to_owned()),
        ],
    )
    .await
    .unwrap_or_default();

    let mut scores: Vec<(String, f64)> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    for row in &reviews {
        let Some(id) = key(row.get("book_id")) else {
            continue;
        };
        let rating = js_number(row.get("rating"));
        let points = 2.0
            + if rating.is_finite() {
                (rating / 5.0).max(0.0)
            } else {
                0.0
            };
        let position = *positions.entry(id.clone()).or_insert_with(|| {
            scores.push((id, 0.0));
            scores.len() - 1
        });
        scores[position].1 += points;
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    scores.truncate(8);

    let ids: Vec<String> = scores.iter().map(|(id, _)| id.clone()).collect();
    let mut found = by_id(
        approved_books(catalog, token, &ids)
            .await
            .unwrap_or_default(),
    );
    let mut weekly: Vec<Value> = scores
        .iter()
        .filter_map(|(id, score)| {
            let mut book = found.remove(id)?;
            set(&mut book, "weekly_score", number(*score));
            Some(book)
        })
        .collect();
    for book in latest {
        if weekly.len() >= 5 {
            break;
        }
        let id = key(book.get("id"));
        if !weekly.iter().any(|item| key(item.get("id")) == id) {
            let mut book = book.clone();
            set(&mut book, "weekly_score", json!(0));
            weekly.push(book);
        }
    }
    weekly.truncate(5);
    weekly
}

/// Número JSON sin `.0` cuando es entero, como lo serializa JavaScript.
fn number(value: f64) -> Value {
    if value.fract() == 0.0 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

async fn upcoming_releases(
    catalog: &CatalogClient,
    token: Option<&str>,
    today: &str,
) -> Result<Vec<Value>, Failure> {
    let rows: Vec<Value> = get_json_as(
        catalog,
        token,
        "/rest/v1/book_editions",
        &[
            (
                "select",
                "id,book_id,title,edition_label,binding,publication_date,cover,source_url"
                    .to_owned(),
            ),
            ("publication_date", "not.is.null".to_owned()),
            ("publication_date", "neq.".to_owned()),
            ("limit", "700".to_owned()),
        ],
    )
    .await?;
    let future = future_editions(rows, today, false);
    let ids = unique(future.iter().map(|(_, e)| key(e.get("book_id"))));
    let mut books = by_id(approved_books(catalog, token, &ids).await?);
    Ok(future
        .iter()
        .filter_map(|(date, edition)| {
            // Cada libro aparece una sola vez: su lanzamiento más próximo.
            let mut book = books.remove(&key(edition.get("book_id"))?)?;
            if truthy(edition.get("cover")) {
                copy(&mut book, "cover", edition, "cover");
            }
            copy(&mut book, "edition_id", edition, "id");
            copy(&mut book, "edition_title", edition, "title");
            for field in ["edition_label", "binding", "source_url"] {
                copy(&mut book, field, edition, field);
            }
            set(&mut book, "publication_date", json!(date));
            copy(
                &mut book,
                "publication_date_label",
                edition,
                "publication_date",
            );
            Some(book)
        })
        .take(10)
        .collect())
}

async fn discovery(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Query(params): Params,
) -> Result<Response, ApiError> {
    let (today, week_ago) = (param(&params, "today"), param(&params, "week_ago"));
    if !valid_today(today) || !iso_instant(week_ago) {
        return Err(Failure::Invalid("La fecha no es válida.").into());
    }
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers);

    let showcase = async {
        let query = [
            ("order", "created_at.desc".to_owned()),
            ("limit", "6".to_owned()),
        ];
        let latest = books_where(&catalog, token, &query).await?;
        let weekly = weekly_books(&catalog, token, week_ago, &latest).await;
        Ok::<_, Failure>((latest, weekly))
    };
    let (showcase, recommended, upcoming) = tokio::join!(
        showcase,
        recommendations(&catalog, token),
        upcoming_releases(&catalog, token, today),
    );
    let (latest, weekly) =
        showcase.map_err(|_| server_error("No se pudieron cargar los últimos libros añadidos."))?;
    let (recommended, authenticated) = recommended?;
    let ready = !recommended.is_empty();
    Ok(private(json!({
        "ok": true,
        "latest": latest,
        "weekly": weekly,
        "upcoming": upcoming.unwrap_or_default(),
        "recommendations": recommended,
        "recommendations_authenticated": authenticated,
        "recommendations_ready": ready,
    })))
}

// ---------------------------------------------------------------- Esperados

async fn release_alerts(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers);
    let (Some(token), Some(legacy)) = (token, legacy_id(&catalog, token).await?) else {
        return Ok(private(
            json!({"ok": true, "authenticated": false, "edition_ids": []}),
        ));
    };
    let query = [
        ("select", "edition_id".to_owned()),
        ("legacy_user_id", format!("eq.{legacy}")),
    ];
    let failure = "No se pudieron consultar tus libros esperados.";
    let reply = send(
        &catalog,
        token,
        Method::GET,
        "/rest/v1/book_release_alerts",
        &query,
        None,
    )
    .await?;
    let rows = reply.map_err(|error| {
        let field = |name| error.get(name).and_then(Value::as_str).unwrap_or_default();
        let missing = field("code") == "42P01"
            || field("message")
                .to_lowercase()
                .contains("book_release_alerts");
        server_error(if missing {
            "Falta activar los libros esperados en Supabase."
        } else {
            failure
        })
    })?;
    let ids: Vec<String> = rows
        .as_array()
        .ok_or_else(|| server_error(failure))?
        .iter()
        .map(|row| string(row.get("edition_id")))
        .filter(|id| !id.is_empty())
        .collect();
    Ok(private(
        json!({"ok": true, "authenticated": true, "edition_ids": ids}),
    ))
}

async fn set_release_alert(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Path(edition_id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Response, ApiError> {
    let sign_in = || {
        api_error(
            StatusCode::UNAUTHORIZED,
            "Inicia sesión para guardar este lanzamiento en Esperados.",
        )
    };
    let token = bearer_token(&headers).ok_or_else(sign_in)?;
    let active = truthy(body.get("active"));
    let failure = if active {
        "No se pudo activar el aviso de lanzamiento."
    } else {
        "No se pudo quitar el libro de Esperados."
    };
    let edition_id = edition_id.trim().to_owned();
    if edition_id.is_empty() {
        return Err(Failure::Invalid("Falta la edición del lanzamiento.").into());
    }
    if !safe_uuid(&edition_id) {
        return Err(Failure::Invalid(failure).into());
    }
    let catalog = catalog.ok_or_else(unconfigured)?;
    let legacy = legacy_id(&catalog, Some(token))
        .await?
        .ok_or_else(sign_in)?;
    if active {
        let row = json!({"legacy_user_id": legacy, "edition_id": edition_id});
        send_json::<Value>(
            &catalog,
            token,
            Method::POST,
            "/rest/v1/book_release_alerts",
            &[("on_conflict", "legacy_user_id,edition_id".to_owned())],
            Some((&row, "resolution=merge-duplicates,return=representation")),
        )
        .await
        .map_err(|_| server_error(failure))?;
    } else {
        delete_rows(
            &catalog,
            token,
            "/rest/v1/book_release_alerts",
            &[
                ("legacy_user_id", format!("eq.{legacy}")),
                ("edition_id", format!("eq.{edition_id}")),
            ],
        )
        .await
        .map_err(|_| server_error(failure))?;
    }
    Ok(private(
        json!({"ok": true, "active": active, "edition_id": edition_id}),
    ))
}

// ---------------------------------------------------------------- Biblioteca en la ficha

async fn user_books(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Query(params): Params,
) -> Result<Response, ApiError> {
    let book_id = param(&params, "book_id");
    if book_id.len() > 200 || book_id.chars().any(char::is_control) {
        return Err(Failure::Invalid("Falta el libro.").into());
    }
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers);
    let (Some(token), Some(legacy)) = (token, legacy_id(&catalog, token).await?) else {
        return Ok(private(
            json!({"ok": true, "authenticated": false, "rows": []}),
        ));
    };
    let mut query = vec![
        ("select", USER_BOOK_FIELDS.to_owned()),
        ("legacy_user_id", format!("eq.{legacy}")),
        ("order", "id.desc".to_owned()),
    ];
    if !book_id.is_empty() {
        query.push(("book_id", format!("eq.{book_id}")));
    }
    let rows: Vec<Value> = get_json(&catalog, token, "/rest/v1/user_books", &query)
        .await
        .map_err(|_| server_error("No se pudo consultar tu biblioteca."))?;
    Ok(private(
        json!({"ok": true, "authenticated": true, "rows": rows}),
    ))
}

// ---------------------------------------------------------------- Autores

/// `edition.campo || book.campo`.
fn either(book: &mut Value, edition: &Value, field: &str) {
    if truthy(edition.get(field)) {
        copy(book, field, edition, field);
    }
}

async fn author(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Query(params): Params,
) -> Result<Response, ApiError> {
    let name = param(&params, "name").trim();
    if name.is_empty() {
        return Err(Failure::Invalid("No se ha indicado ningún autor.").into());
    }
    let today = param(&params, "today");
    if name.chars().count() > MAX_NAME || !valid_today(today) {
        return Err(Failure::Invalid("No se pudo cargar la bibliografía de este autor.").into());
    }
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers);
    let books: Vec<Value> = get_json_as(
        &catalog,
        token,
        "/rest/v1/books",
        &[
            ("select", AUTHOR_FIELDS.to_owned()),
            ("review_status", "eq.approved".to_owned()),
            ("author", format!("ilike.{}", escape_ilike(name))),
            (
                "order",
                "saga_name.asc.nullslast,saga_number.asc.nullslast,title.asc".to_owned(),
            ),
            ("limit", "300".to_owned()),
        ],
    )
    .await
    .map_err(|_| server_error("No se pudo cargar la bibliografía de este autor."))?;
    let books: Vec<Value> = books.into_iter().filter(has_id).collect();

    let ids = unique(books.iter().map(|b| key(b.get("id"))));
    let editions: Vec<Value> = if ids.is_empty() {
        Vec::new()
    } else {
        // Sin ediciones la ficha del autor se muestra igual.
        get_json_as(
            &catalog,
            token,
            "/rest/v1/book_editions",
            &[
                (
                    "select",
                    "id,book_id,title,edition_label,binding,publisher,publication_date,year,pages,language,isbn,cover,source_url,is_primary"
                        .to_owned(),
                ),
                ("book_id", in_list(&ids)),
                ("publication_date", "not.is.null".to_owned()),
                ("publication_date", "neq.".to_owned()),
                ("limit", "600".to_owned()),
            ],
        )
        .await
        .unwrap_or_default()
    };
    let found: HashMap<String, &Value> = books
        .iter()
        .filter_map(|b| Some((key(b.get("id"))?, b)))
        .collect();
    let upcoming: Vec<Value> = future_editions(editions, today, true)
        .iter()
        .filter_map(|(date, edition)| {
            let mut book = (*found.get(&key(edition.get("book_id"))?)?).clone();
            copy(&mut book, "edition_id", edition, "id");
            copy(&mut book, "edition_title", edition, "title");
            for field in ["edition_label", "binding", "source_url", "is_primary"] {
                copy(&mut book, field, edition, field);
            }
            for field in ["publisher", "pages", "language", "isbn", "cover"] {
                either(&mut book, edition, field);
            }
            set(&mut book, "publication_date", json!(date));
            copy(
                &mut book,
                "publication_date_label",
                edition,
                "publication_date",
            );
            Some(book)
        })
        .take(8)
        .collect();

    let author = books
        .first()
        .and_then(|b| b.get("author"))
        .filter(|a| truthy(Some(a)))
        .cloned()
        .unwrap_or_else(|| json!(name));
    Ok(private(
        json!({"ok": true, "author": author, "books": books, "upcoming": upcoming}),
    ))
}

// ---------------------------------------------------------------- Texturas 3D

/// Lista de hasta `MAX_IDS` textos validados.
fn id_list(value: &Value, valid: fn(&str) -> bool) -> Result<Vec<String>, Failure> {
    let invalid = Failure::Invalid("La lista de libros no es válida.");
    let Some(items) = value.as_array().filter(|items| items.len() <= MAX_IDS) else {
        return Err(invalid);
    };
    items
        .iter()
        .map(|item| item.as_str().filter(|s| valid(s)).map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or(invalid)
}

/// `(estado, filas)`: `missing` si el esquema opcional no está instalado.
async fn edition_visuals(
    catalog: &CatalogClient,
    token: Option<&str>,
    ids: &[String],
) -> (&'static str, Vec<Value>) {
    let mut rows = Vec::new();
    for chunk in ids.chunks(MAX_IDS) {
        let mut request = catalog
            .client
            .get(format!(
                "{}/rest/v1/book_edition_visuals",
                catalog.rest_base
            ))
            .header("apikey", &catalog.publishable_key)
            .query(&[
                ("select", VISUAL_FIELDS.to_owned()),
                ("edition_id", in_list(chunk)),
            ]);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        // Se lee aquí el error para distinguir el esquema ausente.
        let Ok(response) = request.send().await else {
            return ("error", Vec::new());
        };
        let ok = response.status().is_success();
        let Ok(body) = response.json::<Value>().await else {
            return ("error", Vec::new());
        };
        match body {
            Value::Array(found) if ok => rows.extend(found),
            error => {
                let field = |name| error.get(name).and_then(Value::as_str).unwrap_or_default();
                let missing = matches!(field("code"), "42P01" | "PGRST205")
                    && field("message")
                        .to_lowercase()
                        .contains("book_edition_visuals");
                return (if missing { "missing" } else { "error" }, Vec::new());
            }
        }
    }
    ("ok", rows)
}

/// `{edition_ids}` → sus texturas; `{book_ids}` → además sus ediciones.
async fn visuals(
    State(catalog): State<Option<CatalogClient>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Response, ApiError> {
    let by_books = body.get("book_ids").is_some();
    let ids = if by_books {
        id_list(&body["book_ids"], |s| {
            !s.is_empty() && s.len() <= 200 && !s.chars().any(char::is_control)
        })?
    } else {
        id_list(&body["edition_ids"], safe_uuid)?
    };
    let catalog = catalog.ok_or_else(unconfigured)?;
    let token = bearer_token(&headers);

    let mut editions: Vec<Value> = Vec::new();
    let edition_ids = if by_books {
        if !ids.is_empty() {
            editions = get_json_as(
                &catalog,
                token,
                "/rest/v1/book_editions",
                &[
                    (
                        "select",
                        "id,book_id,title,edition_label,binding,pages,isbn,cover,is_primary"
                            .to_owned(),
                    ),
                    ("book_id", in_list(&ids)),
                    ("order", "is_primary.desc,created_at.asc".to_owned()),
                ],
            )
            .await
            .map_err(|_| server_error("No se pudieron cargar las ediciones."))?;
        }
        unique(editions.iter().map(|e| key(e.get("id"))))
    } else {
        ids
    };
    let (status, rows) = edition_visuals(&catalog, token, &edition_ids).await;
    Ok(private(json!({
        "ok": true,
        "editions": editions,
        "visuals": rows,
        "visuals_status": status,
    })))
}
