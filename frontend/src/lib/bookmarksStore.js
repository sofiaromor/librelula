// Marcapáginas conseguidos y elegido. Se guardan en los datos de la cuenta
// (user_metadata) para que sigan a la lectora en cualquier dispositivo, con una
// copia local por si no hay red. Es un adorno: ningún fallo interrumpe la web.
import { supabase } from "./supabase.js";
import { DEFAULT_BOOKMARK, bookmarkCollection, lostClubBookmark, mergeBookmarkStates, resolveBookmark } from "./bookmarks.js";
import { getProfileOverview, invalidateProfileOverview } from "./profileApiImpl.js";

export const BOOKMARKS_EVENT = "librelula:marcapaginas";
export const BOOKMARKS_CHANGE_EVENT = "librelula:marcapaginas-guardados";
const states = new Map();

const localKey = (userId) => `librelula:marcapaginas:${userId}`;

function readLocal(userId) {
  try { return JSON.parse(window.localStorage.getItem(localKey(userId)) || "null"); } catch { return null; }
}

async function currentUser() {
  try {
    const { data } = await supabase.auth.getSession();
    return data?.session?.user || null;
  } catch { return null; }
}

function stateFor(user) {
  const state = mergeBookmarkStates(states.get(user.id), readLocal(user.id), user.user_metadata?.bookmarks);
  states.set(user.id, state);
  return state;
}

async function save(user, state) {
  states.set(user.id, state);
  window.dispatchEvent(new CustomEvent(BOOKMARKS_CHANGE_EVENT, { detail: state }));
  try { window.localStorage.setItem(localKey(user.id), JSON.stringify(state)); } catch { /* Sin copia local. */ }
  try {
    const { error } = await supabase.auth.updateUser({ data: { bookmarks: state } });
    return !error;
  } catch { return false; }
}

export async function loadBookmarks() {
  const user = await currentUser();
  return user ? stateFor(user) : mergeBookmarkStates();
}

export async function chooseBookmark(bookmark) {
  const user = await currentUser();
  if (!user) return { synced: false };
  const state = { ...stateFor(user), chosen: resolveBookmark(bookmark), at: Date.now() };
  const synced = await save(user, state);
  return { synced };
}

// Añade marcapáginas conseguidos y avisa solo de los que son nuevos.
export async function unlockBookmarks(ids) {
  const user = await currentUser();
  if (!user) return [];
  const state = stateFor(user);
  const fresh = ids.filter((id) => id !== DEFAULT_BOOKMARK && !state.kept.includes(id));
  if (!fresh.length) return [];
  // El aviso sale ya: guardar en la cuenta puede tardar.
  const saving = save(user, { ...state, kept: [...state.kept, ...fresh] });
  window.dispatchEvent(new CustomEvent(BOOKMARKS_EVENT, { detail: fresh.map(resolveBookmark) }));
  await saving;
  return fresh;
}

// Tras guardar un avance: puede haber libro terminado, racha o reseña nueva.
export async function checkBookmarks() {
  try {
    if (!(await currentUser())) return [];
    invalidateProfileOverview();
    const overview = await getProfileOverview();
    if (!overview?.isOwner || !overview.profile) return [];
    if (lostClubBookmark((await loadBookmarks()).chosen, overview.clubAchievements)) await chooseBookmark(DEFAULT_BOOKMARK);
    return await unlockBookmarks(bookmarkCollection(overview)
      .filter((item) => item.unlocked && !item.id.startsWith("club:"))
      .map((item) => item.id));
  } catch { return []; }
}
