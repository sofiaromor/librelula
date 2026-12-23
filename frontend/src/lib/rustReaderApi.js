// Adaptador opt-in (VITE_RUST_READER=true) para la actividad de Inicio, el
// lector, los lomos personales y el buscador de libros de clubes. Devuelve lo
// mismo que las consultas originales; los archivos siguen en el navegador.
import { call, failure } from "./rustSessionApi.js";

const HOME = "Inicia sesión para ver tu inicio lector.";
const READER = "Inicia sesión para usar el lector.";
const SPINE = "Inicia sesión para guardar un lomo personal.";
const API = "/api/me/reader";

async function currentAccessToken() {
  const { supabase } = await import("./supabase.js");
  const { data } = await supabase.auth.getSession();
  return data?.session?.access_token || null;
}

const query = (values) => new URLSearchParams(values).toString();

// Cada función conserva su mensaje sin sesión; `signIn` vacío admite visitantes.
async function request(path, { signIn = "", fallback, method, body }, options) {
  const token = await (options.getToken || currentAccessToken)();
  if (!token && signIn) throw failure(signIn, 401);
  try {
    const data = await call(path, {
      ...options, getToken: async () => token, requireSession: false, method, body, fallback,
    });
    if (data?.ok !== true) throw failure(fallback, 502);
    return data;
  } catch (error) {
    if (error.status === 401 && signIn) throw failure(signIn, 401);
    throw error;
  }
}

function list(data, key, fallback) {
  if (!Array.isArray(data[key])) throw failure(fallback, 502);
  return data[key];
}

function item(data, key, fallback) {
  if (!data[key] || typeof data[key] !== "object") throw failure(fallback, 502);
  return data[key];
}

// `slice` puede partir un emoji por la mitad y Rust no admitiría el JSON.
const whole = (value) => String(value).replace(/[\uD800-\uDBFF]$/, "");

function uuidSegment(value, message) {
  const id = String(value || "").trim();
  if (!/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id)) throw failure(message, 400);
  return id;
}

// ---- Actividad de Inicio

export async function saveRustWeeklyPageGoal(pageGoal, options = {}) {
  const fallback = "No se pudo guardar tu meta semanal.";
  const data = await request(`${API}/weekly-goal`, { signIn: HOME, fallback, method: "PUT", body: { page_goal: pageGoal } }, options);
  return data.page_goal;
}

export async function recordRustReadingProgress(entry, options = {}) {
  const fallback = "No se pudo registrar la sesión de lectura.";
  const body = { ...entry, note: whole(entry.note) };
  const data = await request(`${API}/progress-log`, { signIn: HOME, fallback, method: "POST", body }, options);
  if (!data.entry) console.warn(fallback);
  return data.entry || null;
}

export async function searchRustReaderPostBooks(search, options = {}) {
  const fallback = "No se pudieron buscar libros del catálogo.";
  const data = await request(`${API}/post-books?${query({ search: whole(search.slice(0, 200)) })}`, { fallback }, options);
  return list(data, "books", fallback);
}

export async function createRustReaderPost({ body, spoiler, bookId, imagePath }, options = {}) {
  const fallback = "No se pudo publicar tu actividad.";
  const sent = { body: whole(body), spoiler, book_id: bookId, image_path: imagePath };
  const data = await request(`${API}/posts`, { signIn: HOME, fallback, method: "POST", body: sent }, options);
  return item(data, "item", fallback);
}

export async function getRustBookThread(bookId, profileId, options = {}) {
  const fallback = "No se pudo cargar tu recorrido lector.";
  const path = `${API}/thread?${query({ book_id: bookId, profile_id: profileId })}`;
  const data = await request(path, { signIn: HOME, fallback }, options);
  if (Array.isArray(data.rows)) return { rows: data.rows };
  return { legacyRows: list(data, "legacy_rows", fallback) };
}

export async function toggleRustActivityLike(activityKey, options = {}) {
  const fallback = "No se pudo actualizar el me gusta.";
  const data = await request(`${API}/likes`, { signIn: HOME, fallback, method: "POST", body: { activity_key: activityKey } }, options);
  return Boolean(data.liked);
}

export async function addRustActivityComment(activityKey, body, options = {}) {
  const fallback = "No se pudo publicar el comentario.";
  const sent = { activity_key: activityKey, body: whole(body) };
  const data = await request(`${API}/comments`, { signIn: HOME, fallback, method: "POST", body: sent }, options);
  return item(data, "item", fallback);
}

// ---- Lector

export async function getRustReaderAssets(bookId, options = {}) {
  const fallback = "No se pudo cargar el libro.";
  const data = await request(`${API}/assets?${query({ book_id: bookId })}`, { fallback }, options);
  return item(data, "book", fallback);
}

export async function getRustReaderDocumentRows(bookId, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const data = await request(`${API}/documents?${query({ book_id: bookId })}`, { signIn: READER, fallback }, options);
  return list(data, "rows", fallback);
}

export async function saveRustReaderDocument(row, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const data = await request(`${API}/documents`, { signIn: READER, fallback, method: "POST", body: row }, options);
  return item(data, "item", fallback);
}

export async function deleteRustReaderDocument(documentId, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const id = uuidSegment(documentId, fallback);
  await request(`${API}/documents/${id}`, { signIn: READER, fallback, method: "DELETE" }, options);
}

export async function getRustReaderState(bookId, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const data = await request(`${API}/state?${query({ book_id: bookId })}`, { signIn: READER, fallback }, options);
  return { progress: data.progress || null, annotations: list(data, "annotations", fallback) };
}

export async function saveRustReaderProgress(row, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const body = { ...row, current_chapter: row.current_chapter && whole(row.current_chapter) };
  const data = await request(`${API}/progress`, { signIn: READER, fallback, method: "PUT", body }, options);
  return item(data, "item", fallback);
}

export async function createRustReaderAnnotation(row, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const body = { ...row, quote: whole(row.quote), note: whole(row.note) };
  const data = await request(`${API}/annotations`, { signIn: READER, fallback, method: "POST", body }, options);
  return item(data, "item", fallback);
}

export async function shareRustReaderAnnotation(annotationId, postId, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const path = `${API}/annotations/${uuidSegment(annotationId, fallback)}/share`;
  const data = await request(path, { signIn: READER, fallback, method: "PUT", body: { shared_post_id: postId } }, options);
  return item(data, "item", fallback);
}

export async function deleteRustReaderAnnotation(annotationId, options = {}) {
  const fallback = "No se pudo acceder al lector.";
  const id = uuidSegment(annotationId, "La anotación no es válida.");
  await request(`${API}/annotations/${id}`, { signIn: READER, fallback, method: "DELETE" }, options);
}

// ---- Lomos personales

async function spineRequest(path, fallback, init, options) {
  try {
    return await request(path, { ...init, signIn: SPINE, fallback }, options);
  } catch (error) {
    if (error.status === 401 || error.status === 404) throw error;
    // El original siempre muestra su propio mensaje en cada paso.
    throw failure(fallback, error.status);
  }
}

export async function getRustReaderSpines(bookId = "", options = {}) {
  const fallback = "Los lomos personales todavía no están disponibles.";
  const suffix = bookId ? `?${query({ book_id: bookId })}` : "";
  const data = await spineRequest(`${API}/spines${suffix}`, fallback, {}, options);
  return list(data, "rows", fallback);
}

export async function saveRustReaderSpine(row, options = {}) {
  await spineRequest(`${API}/spines`, "No se pudo asociar la foto a este libro.", { method: "PUT", body: row }, options);
}

export async function cropRustReaderSpine(row, options = {}) {
  await spineRequest(`${API}/spines`, "No se pudo guardar el recorte del lomo.", { method: "PATCH", body: row }, options);
}

export async function deleteRustReaderSpine(bookId, options = {}) {
  if (!bookId) throw failure("No se pudo identificar el libro.", 400);
  const fallback = "La foto se borró, pero no se pudo limpiar el registro del lomo.";
  await spineRequest(`${API}/spines?${query({ book_id: bookId })}`, fallback, { method: "DELETE" }, options);
}

// ---- Clubes

export async function searchRustClubBooks(search, options = {}) {
  const fallback = "No se pudieron buscar libros del catálogo.";
  const text = whole(String(search || "").trim().slice(0, 400));
  const data = await request(`${API}/club-books?${query({ search: text })}`, { fallback }, options);
  return list(data, "books", fallback);
}
