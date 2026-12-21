// Adaptador opt-in para las rutas Rust con sesión (paso 4 de docs/RUST_MIGRATION.md).
// Solo se usa con VITE_RUST_LIBRARY=true o VITE_RUST_REVIEWS=true; sin ellas,
// la web conserva sus consultas originales a Supabase.
// Envía el token de acceso de la sesión actual al mismo origen y nunca lo
// guarda. Los errores se lanzan con el mensaje y el código que devuelve Rust,
// nunca como datos vacíos.

/** Interruptor de reseñas: se lee aquí para que Vite lo sustituya al compilar. */
export function rustReviewsEnabled() {
  return import.meta.env.VITE_RUST_REVIEWS === "true";
}

async function currentAccessToken() {
  const { supabase } = await import("./supabase.js");
  const { data } = await supabase.auth.getSession();
  return data?.session?.access_token || null;
}

function failure(message, status = 500) {
  const error = new Error(message);
  error.status = status;
  return error;
}

async function call(path, {
  method = "GET", body, requireSession = true, fallback,
  getToken = currentAccessToken, fetchImpl = globalThis.fetch,
} = {}) {
  const token = await getToken();
  if (!token && requireSession) throw failure("Inicia sesión para usar tu biblioteca.", 401);
  const headers = { Accept: "application/json" };
  if (token) headers.Authorization = `Bearer ${token}`;
  if (body !== undefined) headers["Content-Type"] = "application/json";
  let response;
  let data;
  try {
    response = await fetchImpl(path, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: "same-origin",
    });
    data = await response.json();
  } catch {
    throw failure(fallback, 502);
  }
  if (!response.ok || data?.ok === false) {
    const message = typeof data?.error === "string" && data.error.trim() ? data.error : fallback;
    throw failure(message, response.status || 500);
  }
  return data;
}

const segment = (bookId) => encodeURIComponent(String(bookId || "").trim());

function requireItem(data, fallback) {
  if (data?.ok !== true || !data.item || typeof data.item !== "object") throw failure(fallback, 502);
  return { ok: true, item: data.item };
}

export async function fetchRustMyLibrary(options = {}) {
  const fallback = "No se pudo cargar tu biblioteca.";
  const data = await call("/api/me/library", { ...options, fallback });
  if (data?.ok !== true || !Array.isArray(data.items) || !data.counts || typeof data.counts !== "object") {
    throw failure(fallback, 502);
  }
  // Conserva también `books`, como las filas originales de Supabase.
  const items = data.items.map((item) => ({ ...item, books: item.book ?? null }));
  return { profile: data.profile ?? null, items, counts: data.counts };
}

export async function saveRustBookStatus(bookId, status, options = {}) {
  const fallback = "No se pudo guardar el estado del libro.";
  const data = await call(`/api/me/library/${segment(bookId)}/status`, { ...options, method: "PUT", body: { status }, fallback });
  return requireItem(data, fallback);
}

export async function saveRustBookProgress(bookId, progress, options = {}) {
  const fallback = "No se pudo guardar tu progreso.";
  const data = await call(`/api/me/library/${segment(bookId)}/progress`, { ...options, method: "PUT", body: progress, fallback });
  return requireItem(data, fallback);
}

export async function saveRustBookScore(bookId, score, options = {}) {
  const fallback = "No se pudo guardar la puntuación.";
  const data = await call(`/api/me/library/${segment(bookId)}/score`, { ...options, method: "PUT", body: { score }, fallback });
  return requireItem(data, fallback);
}

export async function removeRustBook(bookId, options = {}) {
  const fallback = "No se pudo quitar el libro de tu biblioteca.";
  const data = await call(`/api/me/library/${segment(bookId)}`, { ...options, method: "DELETE", fallback });
  if (data?.ok !== true) throw failure(fallback, 502);
  return { ok: true, book_id: data.book_id };
}

export async function fetchRustBookReviews(bookId, options = {}) {
  const fallback = "No se pudieron cargar las reseñas del libro.";
  const data = await call(`/api/books/${segment(bookId)}/reviews`, { ...options, requireSession: false, fallback });
  if (!data || typeof data.authenticated !== "boolean" || !data.summary || !Array.isArray(data.reviews)
    || !data.insights || !data.options) {
    throw failure(fallback, 502);
  }
  return data;
}

// Como la web, después de guardar o borrar devuelve las reseñas actualizadas.
export async function saveRustBookReview(bookId, body, options = {}) {
  const fallback = "No se pudo guardar tu puntuación o reseña.";
  const saved = await call(`/api/me/reviews/${segment(bookId)}`, { ...options, method: "PUT", body, fallback });
  return { ...(await fetchRustBookReviews(bookId, options)), message: saved.message };
}

// «Mis clubes»: mismas claves que getClubsHub (profile, myClubs, discoverClubs).
export async function fetchRustClubsHub(options = {}) {
  const fallback = "No se pudieron cargar los clubes.";
  const data = await call("/api/me/clubs", { ...options, fallback });
  if (data?.ok !== true || !Array.isArray(data.myClubs) || !Array.isArray(data.discoverClubs)) {
    throw failure(fallback, 502);
  }
  return { profile: data.profile ?? null, myClubs: data.myClubs, discoverClubs: data.discoverClubs };
}

// Ficha del club: mismas claves que getClubDetail. Los mensajes de capítulos
// que aún no puedes leer llegan vacíos y con locked: true.
export async function fetchRustClubDetail(clubId, options = {}) {
  const fallback = "No se pudo abrir el club.";
  const id = Number(clubId);
  if (!Number.isInteger(id) || id <= 0) throw failure(fallback, 400);
  const data = await call(`/api/me/clubs/${id}`, { ...options, fallback });
  if (data?.ok !== true || !data.club || !Array.isArray(data.posts) || !Array.isArray(data.members)) {
    throw failure(fallback, 502);
  }
  const detail = { ...data };
  delete detail.ok;
  return detail;
}

export async function deleteRustBookReview(bookId, target = "all", options = {}) {
  const fallback = "No se pudo borrar tu opinión.";
  const query = new URLSearchParams({ target: String(target || "all") });
  const deleted = await call(`/api/me/reviews/${segment(bookId)}?${query}`, { ...options, method: "DELETE", fallback });
  return { ...(await fetchRustBookReviews(bookId, options)), message: deleted.message };
}
