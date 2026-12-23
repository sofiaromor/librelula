// Adaptador opt-in (VITE_RUST_EDITOR=true) del alta, edición, importación y
// borrado de libros. La normalización y la comparación siguen en
// createBookApi.ts; aquí solo viajan las lecturas y escrituras.
import { call, failure } from "./rustSessionApi.js";

const SIGN_IN = "Inicia sesión para proponer libros.";

/** Se lee aquí para que Vite lo sustituya al compilar (y no exista en Node). */
export function rustEditorEnabled() {
  return Boolean(import.meta.env) && import.meta.env.VITE_RUST_EDITOR === "true";
}

const segment = (id) => {
  const value = String(id ?? "").trim();
  // "." y ".." cambiarían la ruta en lugar de nombrar un libro.
  if (!value || value === "." || value === "..") throw failure("El libro no es válido.", 400);
  return encodeURIComponent(value);
};

async function request(path, fallback, valid, options = {}) {
  let data;
  try {
    data = await call(path, { ...options, fallback });
  } catch (error) {
    if (error.status === 401) throw failure(SIGN_IN, 401);
    throw error;
  }
  if (data?.ok !== true || !valid(data)) throw failure(fallback, 502);
  return data;
}

export async function fetchRustEditorProfile(options = {}) {
  const fallback = "No se pudo comprobar tu perfil.";
  let data;
  try {
    data = await request("/api/me", fallback, (body) => Boolean(body.profile?.id), options);
  } catch (error) {
    throw error.status === 401 ? error : failure(fallback, 500);
  }
  const { id, legacy_id: legacyId, is_admin: isAdmin } = data.profile;
  return { id, legacy_id: legacyId || null, is_admin: Boolean(isAdmin) };
}

// Las identidades llegan como {columns, rows}: se rehacen las filas originales.
const isTable = (table) => Array.isArray(table?.columns) && Array.isArray(table.rows);
const expand = ({ columns, rows }) =>
  rows.map((row) => Object.fromEntries(columns.map((column, index) => [column, row[index]])));

export async function fetchRustIdentities(options = {}) {
  const data = await request("/api/editor/identities", "No se pudo comparar el archivo con el catálogo actual.",
    (body) => isTable(body.books) && isTable(body.editions), options);
  return { books: expand(data.books), editions: expand(data.editions) };
}

export async function fetchRustWorks(options = {}) {
  const data = await request("/api/editor/identities?only=books", "No se pudo comprobar la obra principal.",
    (body) => isTable(body.books), options);
  return expand(data.books);
}

export async function findRustCatalogBook(bookId, fallback = "No se pudo comprobar la obra principal.", options = {}) {
  const data = await request(`/api/editor/books/${segment(bookId)}`, fallback, (body) => "book" in body, options);
  return data.book;
}

export async function fetchRustCatalogEditions(bookId, options = {}) {
  const data = await request(`/api/editor/books/${segment(bookId)}/editions`,
    "No se pudieron consultar las ediciones.", (body) => Array.isArray(body.editions),
    { ...options, requireSession: false });
  return data.editions;
}

export async function createRustCatalogBook(body, fallback = "No se pudo crear el libro.", options = {}) {
  try {
    const data = await request("/api/editor/books", fallback, (reply) => Boolean(reply.book?.id),
      { ...options, method: "POST", body });
    return data.book;
  } catch (error) {
    // La misma ruta sirve para crear e importar; cada flujo conserva su mensaje.
    if (error.message === "No se pudo crear el libro.") throw failure(fallback, error.status);
    throw error;
  }
}

export async function createRustCatalogEdition(bookId, body, options = {}) {
  const data = await request(`/api/editor/books/${segment(bookId)}/editions`,
    "No se pudieron consultar las ediciones.", (reply) => Boolean(reply.edition?.id),
    { ...options, method: "POST", body });
  return data.edition;
}

export async function updateRustCatalogBook(bookId, body, options = {}) {
  const data = await request(`/api/editor/books/${segment(bookId)}`, "No se pudo actualizar el libro.",
    (reply) => Boolean(reply.book?.id), { ...options, method: "PUT", body });
  return { ok: true, book: data.book };
}

export async function deleteRustCatalogBook(bookId, options = {}) {
  const data = await request(`/api/editor/books/${segment(bookId)}`, "No se pudo eliminar el libro.",
    (reply) => reply.deleted === true, { ...options, method: "DELETE" });
  return { ok: true, deleted: true, id: data.id };
}

export async function saveRustEditionVisual(editionId, visual, options = {}) {
  const data = await request(`/api/editor/editions/${encodeURIComponent(editionId)}/visual`,
    "No se pudieron guardar las texturas de esta edición.", (reply) => Boolean(reply.visual),
    { ...options, method: "PUT", body: { visual } });
  return data.visual;
}
