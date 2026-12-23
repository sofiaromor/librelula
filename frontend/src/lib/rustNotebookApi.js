// Adaptador opt-in (VITE_RUST_NOTEBOOK=true) para post-its, mis reseñas,
// propuestas y moderación. Mismos resultados y mensajes que las funciones
// originales; Rust devuelve las filas y ellas las siguen normalizando.
import { call, failure } from "./rustSessionApi.js";

async function currentAccessToken() {
  const { supabase } = await import("./supabase.js");
  const { data } = await supabase.auth.getSession();
  return data?.session?.access_token || null;
}

const text = (value) => String(value || "").trim();

// Lee el token una vez para dar el mensaje propio de cada función sin sesión.
async function session(options) {
  const token = await (options.getToken || currentAccessToken)();
  return token ? { ...options, getToken: async () => token } : null;
}

function bookSegment(value, message) {
  const id = text(value);
  // Un id «.» o «..» cambiaría la ruta de la URL.
  if (!id || id === "." || id === "..") throw failure(message, 400);
  return encodeURIComponent(id);
}

export async function getRustBookPostits({ bookId }, normalize, options = {}) {
  const fallback = "No se pudieron cargar tus post-its.";
  const anonymous = { authenticated: false, postits: [] };
  const auth = await session(options);
  if (!auth) return anonymous;
  const id = text(bookId);
  if (!id) throw failure("No se ha indicado el libro.", 400);
  let data;
  try {
    data = await call(`/api/notebook/postits?${new URLSearchParams({ book_id: id })}`, { ...auth, fallback });
  } catch (error) {
    if (error.status === 401) return anonymous;
    throw error;
  }
  if (typeof data?.authenticated !== "boolean" || !Array.isArray(data.postits)) throw failure(fallback, 502);
  return { authenticated: data.authenticated, postits: data.postits.map(normalize) };
}

export async function createRustBookPostit({ book_id, quote, page, color }, normalize, options = {}) {
  const fallback = "No se pudo guardar el post-it.";
  const auth = await session(options);
  if (!auth) throw failure("Inicia sesión para guardar post-its.", 401);
  const body = { book_id: text(book_id), quote: text(quote), page, color: text(color) };
  const data = await call("/api/notebook/postits", { ...auth, method: "POST", body, fallback });
  if (!data?.postit) throw failure(fallback, 502);
  return { authenticated: true, postit: normalize(data.postit) };
}

export async function deleteRustBookPostit({ id }, options = {}) {
  const fallback = "No se pudo eliminar el post-it.";
  const auth = await session(options);
  if (!auth) throw failure("Inicia sesión para eliminar post-its.", 401);
  const postitId = Number(id);
  if (!Number.isInteger(postitId) || postitId < 1) throw failure("No se ha indicado el post-it.", 400);
  const data = await call(`/api/notebook/postits/${postitId}`, { ...auth, method: "DELETE", fallback });
  if (data?.deleted !== true) throw failure(fallback, 502);
  return { authenticated: true, deleted: true, id: postitId };
}

export async function getRustMyReviews(normalize, options = {}) {
  const fallback = "No se pudieron cargar tus reseñas.";
  const anonymous = { authenticated: false, reviews: [] };
  const auth = await session(options);
  if (!auth) return anonymous;
  let data;
  try {
    data = await call("/api/notebook/reviews", { ...auth, fallback });
  } catch (error) {
    if (error.status === 401) return anonymous;
    throw error;
  }
  if (typeof data?.authenticated !== "boolean" || !Array.isArray(data.rows) || !Array.isArray(data.books)) {
    throw failure(fallback, 502);
  }
  return data.authenticated ? { authenticated: true, reviews: normalize(data.rows, data.books) } : anonymous;
}

async function items(path, auth, fallback) {
  const data = await call(path, { ...auth, fallback });
  if (data?.ok !== true || !Array.isArray(data.items)) throw failure(fallback, 502);
  return data.items;
}

export async function getRustMyBookProposals(options = {}) {
  const auth = await session(options);
  return auth ? items("/api/notebook/proposals", auth, "No se pudieron cargar tus propuestas.") : [];
}

async function moderator(options) {
  const auth = await session(options);
  if (!auth) throw failure("Inicia sesión para revisar propuestas.", 401);
  return auth;
}

export async function getRustPendingBookProposals(options = {}) {
  return items("/api/notebook/moderation", await moderator(options), "No se pudieron cargar las propuestas.");
}

async function moderate(bookId, action, body, fallback, options) {
  const auth = await moderator(options);
  const path = `/api/notebook/moderation/${bookSegment(bookId, fallback)}/${action}`;
  const data = await call(path, { ...auth, method: "PUT", body, fallback });
  if (data?.ok !== true || !data.item) throw failure(fallback, 502);
  return data.item;
}

export async function approveRustBookProposal(bookId, options = {}) {
  return moderate(bookId, "approve", undefined, "No se pudo aprobar la propuesta.", options);
}

export async function rejectRustBookProposal(bookId, note = "", options = {}) {
  return moderate(bookId, "reject", { note: text(note) }, "No se pudo rechazar la propuesta.", options);
}
