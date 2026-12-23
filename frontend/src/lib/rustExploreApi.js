// Adaptador opt-in (VITE_RUST_EXPLORE=true) de sagas, descubrimiento, esperados,
// biblioteca de la ficha, autores y texturas 3D. Sin sesión, lo público se pide
// sin token; con sesión, Rust añade los datos personales.
import { call, failure } from "./rustSessionApi.js";
import { getSagaSearchCandidates } from "./sagaIdentity.js";
import { normalizeBookVisual, pickVisualEdition } from "./book3dGeometry.js";

const EDITIONS_WARNING = "No se pudieron cargar las ediciones. La estantería sigue disponible con las portadas actuales.";
const VISUALS_WARNING = "No se pudieron cargar las texturas de las ediciones. Puedes seguir usando los libros con sus portadas.";
const BATCH = 100;

async function currentToken() {
  const { supabase } = await import("./supabase.js");
  const { data } = await supabase.auth.getSession();
  return data?.session?.access_token || null;
}

// La fecha de hoy depende de la zona horaria del navegador, no del servidor.
function localToday() {
  const now = new Date();
  const two = (value) => String(value).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

async function read(path, fallback, options, valid) {
  const data = await call(path, { ...options, requireSession: false, fallback });
  if (data?.ok !== true || !valid(data)) throw failure(fallback, 502);
  return data;
}

export async function fetchRustSagaBooks({ sagaKey = "", sagaName = "" } = {}, options = {}) {
  const cleanKey = String(sagaKey || "").trim();
  const cleanName = String(sagaName || "").trim();
  if (!cleanKey && !cleanName) return [];
  const { keys, names } = getSagaSearchCandidates(cleanKey, cleanName);
  const query = new URLSearchParams([
    ...keys.map((key) => ["key", key]),
    ...names.map((name) => ["name", name]),
  ]);
  const data = await read(`/api/explore/sagas?${query}`, "No se pudieron cargar los libros de esta saga.",
    options, (body) => Array.isArray(body.books));
  return data.books;
}

export async function fetchRustDiscovery(options = {}) {
  const query = new URLSearchParams({
    today: localToday(),
    week_ago: new Date(Date.now() - (7 * 24 * 60 * 60 * 1000)).toISOString(),
  });
  return read(`/api/explore/discovery?${query}`, "No se pudieron cargar los últimos libros añadidos.", options,
    (body) => ["latest", "weekly", "upcoming", "recommendations"].every((key) => Array.isArray(body[key])));
}

export async function fetchRustReleaseAlerts(options = {}) {
  const data = await read("/api/explore/release-alerts", "No se pudieron consultar tus libros esperados.",
    options, (body) => Array.isArray(body.edition_ids));
  return { authenticated: Boolean(data.authenticated), edition_ids: data.edition_ids };
}

export async function setRustReleaseAlert({ editionId, active }, options = {}) {
  const fallback = active ? "No se pudo activar el aviso de lanzamiento." : "No se pudo quitar el libro de Esperados.";
  const token = await (options.getToken || currentToken)();
  if (!token) throw failure("Inicia sesión para guardar este lanzamiento en Esperados.", 401);
  const id = String(editionId || "").trim();
  if (!id) throw failure("Falta la edición del lanzamiento.", 400);
  const data = await call(`/api/explore/release-alerts/${encodeURIComponent(id)}`, {
    ...options, getToken: async () => token, method: "PUT", body: { active: Boolean(active) }, fallback,
  });
  if (data?.ok !== true) throw failure(fallback, 502);
  return { ok: true, active: Boolean(active), edition_id: id };
}

// Misma forma que getCatalogUserBooks; `mapRow` es su mapUserBookRow.
export async function fetchRustUserBooks({ bookId = "" } = {}, mapRow, options = {}) {
  const query = bookId ? `?${new URLSearchParams({ book_id: String(bookId) })}` : "";
  const data = await read(`/api/explore/user-books${query}`, "No se pudo consultar tu biblioteca.",
    options, (body) => Array.isArray(body.rows));
  if (!data.authenticated) return { authenticated: false, item: null, items: {} };
  if (bookId) return { authenticated: true, item: mapRow(data.rows[0] || null) };
  const items = {};
  for (const row of data.rows) {
    const key = String(row.book_id || "");
    if (key && !items[key]) items[key] = mapRow(row);
  }
  return { authenticated: true, items };
}

export async function fetchRustAuthorProfile(authorName, options = {}) {
  const name = String(authorName || "").trim();
  if (!name) throw new Error("No se ha indicado ningún autor.");
  const query = new URLSearchParams({ name, today: localToday() });
  const data = await read(`/api/explore/authors?${query}`, "No se pudo cargar la bibliografía de este autor.",
    options, (body) => Array.isArray(body.books) && Array.isArray(body.upcoming));
  return { author: data.author, books: data.books, upcoming: data.upcoming };
}

function postVisuals(body, options) {
  return read("/api/explore/visuals", VISUALS_WARNING, { ...options, method: "POST", body },
    (data) => Array.isArray(data.editions) && Array.isArray(data.visuals));
}

function withVisuals(editions, rows) {
  const byId = new Map(rows.map((row) => [row.edition_id, normalizeBookVisual(row)]));
  return editions.map((edition) => ({ ...edition, visual: byId.get(edition.id) || null }));
}

// Si las texturas fallan, las ediciones se devuelven tal cual, como en la web.
const withoutVisuals = (editions, status) => ({
  editions, warning: status === "missing" ? "" : VISUALS_WARNING,
});

export async function attachRustEditionVisuals(editions, options = {}) {
  if (!editions?.length) return { editions: editions || [], warning: "" };
  const ids = editions.map((edition) => edition.id);
  const rows = [];
  for (let i = 0; i < ids.length; i += BATCH) {
    let data;
    try {
      data = await postVisuals({ edition_ids: ids.slice(i, i + BATCH) }, options);
    } catch {
      return withoutVisuals(editions, "error");
    }
    if (data.visuals_status !== "ok") return withoutVisuals(editions, data.visuals_status);
    rows.push(...data.visuals);
  }
  return { editions: withVisuals(editions, rows), warning: "" };
}

export async function attachRustLibraryVisuals(items, options = {}) {
  const bookIds = [...new Set(items.map((item) => item.book_id).filter(Boolean))];
  if (!bookIds.length) return { items, warning: "" };
  const editions = [];
  const rows = [];
  let status = "ok";
  // Cada lote trae sus ediciones y texturas en una sola petición.
  for (let i = 0; i < bookIds.length; i += BATCH) {
    let data;
    try {
      data = await postVisuals({ book_ids: bookIds.slice(i, i + BATCH).map(String) }, options);
    } catch {
      return { items, warning: EDITIONS_WARNING };
    }
    editions.push(...data.editions);
    rows.push(...data.visuals);
    if (status === "ok") status = data.visuals_status;
  }
  const attached = status === "ok"
    ? { editions: withVisuals(editions, rows), warning: "" }
    : withoutVisuals(editions, status);
  const byBook = new Map();
  attached.editions.forEach((edition) => {
    if (!byBook.has(edition.book_id)) byBook.set(edition.book_id, []);
    byBook.get(edition.book_id).push(edition);
  });
  return {
    items: items.map((item) => {
      const candidates = byBook.get(item.book_id) || [];
      return { ...item, editions: candidates, visual_edition: pickVisualEdition(item.book, candidates) };
    }),
    warning: attached.warning,
  };
}
