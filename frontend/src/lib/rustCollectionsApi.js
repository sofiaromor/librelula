// Adaptador opt-in para las colecciones en Rust (VITE_RUST_COLLECTIONS=true).
// Devuelve lo mismo que collectionsApi.js y libraryCollections.js.
import { call, failure } from "./rustSessionApi.js";

const clean = (value) => String(value ?? "").trim();
const segment = (value) => encodeURIComponent(clean(value));

async function currentSession() {
  const { supabase } = await import("./supabase.js");
  const { data, error } = await supabase.auth.getSession();
  if (error) throw error;
  return data?.session || null;
}

// Pide a Rust y exige `ok: true`, para no tomar una respuesta rara como datos.
async function ask(path, options, fallback) {
  const data = await call(path, { ...options, fallback });
  if (data?.ok !== true) throw failure(fallback, 502);
  return data;
}

export async function fetchRustPublicCollections({ creatorId = null, limit = 12 } = {}, options = {}) {
  const fallback = "No se pudieron cargar las colecciones.";
  const query = new URLSearchParams({ limit: String(Math.trunc(Math.min(30, Math.max(1, Number(limit) || 12)))) });
  if (creatorId) query.set("creator_id", String(creatorId));
  const data = await ask(`/api/collections/public?${query}`, { ...options, requireSession: false }, fallback);
  if (!Array.isArray(data.collections)) throw failure(fallback, 502);
  return data.collections;
}

export async function toggleRustCollectionLike(collectionId, liked, options = {}) {
  const fallback = "No se pudo actualizar el me gusta.";
  if (!(await currentSession())) throw failure("Inicia sesión para continuar.", 401);
  const id = String(collectionId || "").trim();
  if (!id) throw failure("Falta la colección.", 400);
  await ask(`/api/collections/${segment(id)}/like`, { ...options, method: liked ? "PUT" : "DELETE" }, fallback);
  return { liked: Boolean(liked) };
}

export async function createRustReaderCollection({ title, description, bookIds = [] }, options = {}) {
  const fallback = "No se pudo crear la colección.";
  const body = {
    title: String(title || ""),
    description: String(description || ""),
    book_ids: (Array.isArray(bookIds) ? bookIds : []).map((id) => String(id || "")),
  };
  const data = await ask("/api/collections/reader", { ...options, method: "POST", body }, fallback);
  if (!data.collection?.id) throw failure(fallback, 502);
  return data.collection;
}

export async function fetchRustProfileCollections(profileId, options = {}) {
  const fallback = "No se pudieron cargar las colecciones.";
  const session = await currentSession();
  const ownerId = clean(profileId) || session?.user?.id || "";
  if (!ownerId) return { available: true, collections: [], viewerId: "" };
  const data = await ask(`/api/collections/library/profile/${segment(ownerId)}`, { ...options, requireSession: false }, fallback);
  if (!Array.isArray(data.collections)) throw failure(fallback, 502);
  const viewerId = data.viewerId || "";
  if (data.unavailable) return { available: false, unavailable: true, collections: [], viewerId };
  return { available: true, viewerId, collections: data.collections };
}

// `Unavailable` es CollectionUnavailableError, para que la web lo siga detectando.
function checkSchema(data, Unavailable) {
  if (data.unavailable) throw new Unavailable();
  return data;
}

export async function saveRustLibraryCollection(draft, Unavailable, options = {}) {
  const fallback = "No se pudo guardar la colección.";
  if (!(await currentSession())) throw new Error("Inicia sesión para guardar una colección.");
  const body = {
    name: clean(draft?.name),
    description: clean(draft?.description),
    visibility: draft?.visibility,
    accent_color: clean(draft?.accentColor || draft?.accent_color),
    book_ids: (draft?.bookIds || []).map(clean),
  };
  if (!body.name) throw new Error("Ponle un nombre a la colección.");
  const id = clean(draft?.id);
  const path = id ? `/api/collections/library/${segment(id)}` : "/api/collections/library";
  const data = checkSchema(await ask(path, { ...options, method: id ? "PUT" : "POST", body }, fallback), Unavailable);
  if (!data.id) throw failure(fallback, 502);
  return data.id;
}

export async function deleteRustLibraryCollection(collectionId, Unavailable, options = {}) {
  const id = clean(collectionId);
  if (!id) return;
  const fallback = "No se pudo eliminar la colección.";
  checkSchema(await ask(`/api/collections/library/${segment(id)}`, { ...options, method: "DELETE" }, fallback), Unavailable);
}

export async function setRustCollectionFollow(collectionId, shouldFollow, Unavailable, options = {}) {
  if (!(await currentSession())) throw new Error("Inicia sesión para seguir colecciones.");
  const id = clean(collectionId);
  if (!id) throw new Error("No se pudo identificar la colección.");
  const fallback = shouldFollow ? "No se pudo seguir la colección." : "No se pudo dejar de seguir la colección.";
  const method = shouldFollow ? "PUT" : "DELETE";
  checkSchema(await ask(`/api/collections/library/${segment(id)}/follow`, { ...options, method }, fallback), Unavailable);
}
