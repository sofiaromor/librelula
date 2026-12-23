// Adaptador de amigos y notificaciones en Rust (VITE_RUST_SOCIAL=true).
// Devuelve los mismos valores que friendsApi.js y notificationsApi.js.
import { call, failure } from "./rustSessionApi.js";
import { normalizeNotification } from "./notificationUtils.js";

const BASE = "/api/me/social";
const NOTIFICATION_LIMIT = 40;
const LOGIN = "Inicia sesión para añadir amigos.";
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

// Los ids van en la ruta: solo UUID, para que nada cambie de ruta (p. ej. "..").
function profilePath(prefix, profileId, fallback) {
  const id = String(profileId || "");
  if (!UUID.test(id)) throw failure(fallback, 400);
  return `${BASE}/${prefix}/${id}`;
}

async function request(path, fallback, options, { login = LOGIN, ...init } = {}) {
  try {
    const data = await call(path, { ...options, ...init, fallback });
    if (data?.ok !== true) throw failure(fallback, 502);
    return data;
  } catch (error) {
    if (error.status === 401) throw failure(login, 401);
    throw error;
  }
}

function requireList(value, fallback) {
  if (!Array.isArray(value)) throw failure(fallback, 502);
  return value;
}

export async function getRustSocialProfile(options = {}) {
  const fallback = "No se pudo cargar tu perfil social.";
  const data = await request(`${BASE}/profile`, fallback, options);
  if (!data.profile) throw failure(fallback, 502);
  return data.profile;
}

// Recibe el código ya limpio por searchProfileByFriendCode.
export async function searchRustProfile(code, options = {}) {
  const fallback = "No se pudo buscar ese código.";
  if (!code) throw failure("Introduce un Código Librélula.", 400);
  const data = await request(`${BASE}/search?${new URLSearchParams({ code })}`, fallback, options);
  if (data.profile === undefined) throw failure(fallback, 502);
  return data.profile;
}

export async function followRustProfile(profileId, options = {}) {
  const fallback = "No se pudo añadir a esta persona.";
  if (!profileId) throw failure("No puedes seguirte a ti misma.", 400);
  await request(profilePath("following", profileId, fallback), fallback, options, { method: "PUT" });
  return true;
}

export async function unfollowRustProfile(profileId, options = {}) {
  const fallback = "No se pudo dejar de seguir.";
  await request(profilePath("following", profileId, fallback), fallback, options, { method: "DELETE" });
  return true;
}

export async function getRustFollowingProfiles(options = {}) {
  const fallback = "No se pudieron cargar tus amigos.";
  const data = await request(`${BASE}/following`, fallback, options);
  return requireList(data.items, fallback);
}

export async function getRustProfileConnections(profileId, direction, options = {}) {
  if (!profileId) return [];
  const fallback = "No se pudieron cargar las conexiones.";
  const query = new URLSearchParams({ direction: direction === "following" ? "following" : "followers" });
  const data = await request(`${profilePath("connections", profileId, fallback)}?${query}`, fallback, options, { login: fallback });
  return requireList(data.items, fallback);
}

const NO_SESSION = "Inicia sesión para continuar.";

export async function getRustNotifications(limit = NOTIFICATION_LIMIT, options = {}) {
  const fallback = "No se pudieron cargar las notificaciones.";
  const safeLimit = Math.trunc(Math.max(1, Math.min(NOTIFICATION_LIMIT, Number(limit) || NOTIFICATION_LIMIT)));
  let data;
  try {
    data = await request(`${BASE}/notifications?limit=${safeLimit}`, fallback, options, { login: NO_SESSION });
  } catch (error) {
    if (error.status === 401) return { available: false, notifications: [], unreadCount: 0 };
    throw error;
  }
  return {
    available: Boolean(data.available),
    notifications: requireList(data.notifications, fallback).map(normalizeNotification).filter(Boolean),
    unreadCount: Number(data.unreadCount || 0),
  };
}

export async function markRustNotificationsRead(ids = [], options = {}) {
  const fallback = "No se pudieron marcar las notificaciones.";
  const cleanIds = [...new Set((ids || []).map((id) => String(id || "").trim()).filter(Boolean))].slice(0, NOTIFICATION_LIMIT);
  let data;
  try {
    data = await request(`${BASE}/notifications/read`, fallback, options, {
      login: NO_SESSION, method: "PUT", body: { ids: cleanIds },
    });
  } catch (error) {
    if (error.status === 401) return { available: false, count: 0 };
    throw error;
  }
  return { available: Boolean(data.available), count: Number(data.count || 0) };
}
