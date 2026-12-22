// Adaptador opt-in del perfil lector (VITE_RUST_PROFILE=true). El resumen llega
// como filas sin normalizar: las ordena y completa profileApiImpl.js.

import { call, failure } from "./rustSessionApi.js";

const OVERVIEW_LISTS = ["userBooks", "progressLogs", "favoriteRows", "authorRows", "books"];

export async function fetchRustProfileOverview(profileId = "", options = {}) {
  const fallback = "No se pudo cargar el perfil lector.";
  const path = profileId
    ? `/api/profiles/${encodeURIComponent(profileId)}/overview`
    : "/api/me/profile/overview";
  const data = await call(path, { ...options, fallback });
  if (data?.ok !== true || !data.viewer_id || !data.profile || !data.social || !data.circle
    || !data.achievements || !data.collections || OVERVIEW_LISTS.some((key) => !Array.isArray(data[key]))) {
    throw failure(fallback, 502);
  }
  return data;
}

// `signIn` sustituye al mensaje genérico de sesión por el de cada operación.
async function save(route, body, { fallback, signIn, signInStatus = 401 }, options) {
  let data;
  try {
    data = await call(`/api/me/profile/${route}`, { ...options, method: "PUT", body, fallback });
  } catch (error) {
    if (error.status === 401) throw failure(signIn, signInStatus);
    throw error;
  }
  if (data?.ok !== true || !data.profile_id || data.value === undefined) throw failure(fallback, 502);
  return { profileId: data.profile_id, value: data.value };
}

export const saveRustProfileAvatar = (avatar, options = {}) => save("avatar", { avatar }, {
  fallback: "No se pudo guardar el icono.",
  signIn: "Inicia sesión para cambiar tu icono.",
}, options);

export const saveRustProfileBio = (bio, options = {}) => save("bio", { bio }, {
  fallback: "No se pudo guardar la descripción.",
  signIn: "Inicia sesión para editar tu descripción.",
}, options);

export const saveRustVisualSettings = (settings, options = {}) => save("visual-settings", { settings }, {
  fallback: "No se pudieron guardar los ajustes visuales.",
  signIn: "Inicia sesión para guardar estos ajustes.",
}, options);

export const saveRustFeaturedCollection = (collectionId, options = {}) => save("featured-collection", { collection_id: collectionId }, {
  fallback: "No se pudo guardar la colección destacada.",
  signIn: "Inicia sesión para elegir tu colección.",
}, options);

// Sin sesión, los favoritos dan el mismo 400 que la web.
export const saveRustFavoriteBooks = (bookIds, options = {}) => save("favorite-books", { book_ids: bookIds }, {
  fallback: "No se pudieron guardar tus favoritos.",
  signIn: "No se pudo abrir tu biblioteca.",
  signInStatus: 400,
}, options);

export const saveRustFavoriteAuthors = (authorNames, options = {}) => save("favorite-authors", { author_names: authorNames }, {
  fallback: "No se pudieron guardar tus autores favoritos.",
  signIn: "No se pudo abrir tu perfil.",
  signInStatus: 400,
}, options);

export const saveRustFeaturedBooks = (bookIds, options = {}) => save("featured-books", { book_ids: bookIds }, {
  fallback: "No se pudo guardar el expositor.",
  signIn: "Inicia sesión para personalizar tu expositor.",
}, options);
