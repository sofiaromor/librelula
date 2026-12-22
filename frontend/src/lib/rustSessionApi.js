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

export function failure(message, status = 500) {
  const error = new Error(message);
  error.status = status;
  return error;
}

// Lo comparten los demás adaptadores de Rust.
export async function call(path, {
  method = "GET", body, requireSession = true, fallback,
  getToken = currentAccessToken, fetchImpl = globalThis.fetch,
} = {}) {
  const token = await getToken();
  if (!token && requireSession) throw failure("Inicia sesión para continuar.", 401);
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

function rustId(value, fallback) {
  const id = Number(value);
  if (!Number.isInteger(id) || id <= 0) throw failure(fallback, 400);
  return id;
}

// Acciones en los clubes: mismos resultados que las funciones de clubsApi.js.
async function clubAction(path, options, method, body, fallback) {
  const data = await call(path, { ...options, method, body, fallback });
  if (data?.ok !== true) throw failure(fallback, 502);
  return data;
}

export async function joinRustClub(clubId, inviteCode = "", options = {}) {
  const fallback = "No se pudo entrar en el club.";
  const body = { invite_code: String(inviteCode || "").trim() };
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/membership`, options, "PUT", body, fallback);
  return true;
}

export async function joinRustClubByCode(inviteCode, options = {}) {
  const fallback = "No se pudo usar la invitación.";
  const data = await clubAction("/api/me/clubs/join", options, "POST", { invite_code: inviteCode }, fallback);
  return rustId(data.club_id, fallback);
}

export async function leaveRustClub(clubId, options = {}) {
  const fallback = "No se pudo abandonar el club.";
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/membership`, options, "DELETE", undefined, fallback);
  return true;
}

export async function saveRustClubProgress(clubId, { currentChapter, currentPage, progress }, options = {}) {
  const fallback = "No se pudo guardar tu progreso.";
  const body = { current_chapter: currentChapter, current_page: currentPage, progress };
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/progress`, options, "PUT", body, fallback);
  return true;
}

export async function markRustClubRead(clubId, options = {}) {
  const fallback = "No se pudo marcar el chat como leído.";
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/read`, options, "PUT", undefined, fallback);
  return true;
}

export async function createRustClubPost(clubId, post, options = {}) {
  const fallback = "No se pudo publicar el mensaje.";
  const data = await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/posts`, options, "POST", {
    channel: post.channel,
    chapter_number: post.chapterNumber,
    parent_post_id: post.parentPostId ? rustId(post.parentPostId, "No se ha podido identificar el mensaje al que respondes.") : null,
    content: post.content,
    quote_text: post.quoteText,
    image_path: post.imagePath,
    contains_spoilers: Boolean(post.containsSpoilers),
  }, fallback);
  return { id: rustId(data.id, fallback) };
}

export async function toggleRustClubReaction(postId, reaction, options = {}) {
  const fallback = "No se pudo guardar la reacción.";
  const data = await clubAction(`/api/me/club-posts/${rustId(postId, fallback)}/reaction`, options, "POST", { reaction }, fallback);
  return Boolean(data.active);
}

export async function moderateRustClubPost(postId, action, options = {}) {
  const fallback = "No se pudo moderar el mensaje.";
  await clubAction(`/api/me/club-posts/${rustId(postId, fallback)}/moderation`, options, "PUT", { action }, fallback);
  return true;
}

// Gestión del club: citas, miembros, ajustes, capítulos, plan y marcapáginas.
const meetingBody = (values) => ({
  title: values.title,
  starts_at: values.startsAt,
  ends_at: values.endsAt || null,
  location: values.location,
  description: values.description,
  event_type: values.eventType,
});

export async function createRustClubMeeting(clubId, values, options = {}) {
  const fallback = "No se pudo crear el evento.";
  const data = await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/meetings`, options, "POST", meetingBody(values), fallback);
  return { id: rustId(data.id, fallback) };
}

export async function updateRustClubMeeting(meetingId, values, options = {}) {
  const fallback = "No se pudo editar el evento.";
  await clubAction(`/api/me/club-meetings/${rustId(meetingId, fallback)}`, options, "PUT", meetingBody(values), fallback);
  return true;
}

export async function deleteRustClubMeeting(meetingId, options = {}) {
  const fallback = "No se pudo eliminar el evento.";
  await clubAction(`/api/me/club-meetings/${rustId(meetingId, fallback)}`, options, "DELETE", undefined, fallback);
  return true;
}

export async function setRustClubMemberRole(clubId, userId, role, options = {}) {
  const fallback = "No se pudo cambiar el rol.";
  const body = { role: role === "moderator" ? "moderator" : "member" };
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/members/${segment(userId)}`, options, "PUT", body, fallback);
  return true;
}

export async function removeRustClubMember(clubId, userId, options = {}) {
  const fallback = "No se pudo retirar a la persona del club.";
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/members/${segment(userId)}`, options, "DELETE", undefined, fallback);
  return true;
}

export async function deleteRustClub(clubId, options = {}) {
  const fallback = "No se pudo eliminar el club.";
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}`, options, "DELETE", undefined, fallback);
  return true;
}

export async function saveRustClubSettings(clubId, settings, options = {}) {
  const fallback = "No se pudieron guardar los ajustes del club.";
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/settings`, options, "PUT", {
    name: settings.name,
    description: settings.description,
    visibility: settings.visibility === "private" ? "private" : "public",
    banner_url: settings.bannerUrl,
    icon_url: settings.iconUrl,
    rules: settings.rules,
  }, fallback);
  return true;
}

export async function replaceRustClubChapters(clubId, chapters, options = {}) {
  const fallback = "No se pudieron guardar los capítulos.";
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/chapters`, options, "PUT", { chapters }, fallback);
  return true;
}

export async function saveRustClubPlan(clubId, plan, options = {}) {
  const fallback = "No se pudo guardar el plan de lectura.";
  await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/plan`, options, "PUT", {
    enabled: Boolean(plan.enabled),
    unlocked_chapter: plan.unlockedChapter,
    next_unlock_at: plan.nextUnlockAt || null,
    interval_days: plan.intervalDays,
    chapters_per_period: plan.chaptersPerPeriod,
  }, fallback);
  return true;
}

export async function awardRustClubBookmark(clubId, userId, label, description = "", options = {}) {
  const fallback = "No se pudo conceder el marcapáginas.";
  const data = await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/bookmarks`, options, "POST", {
    user_id: userId, label, description,
  }, fallback);
  return rustId(data.id, fallback);
}

export async function revokeRustClubBookmark(bookmarkId, options = {}) {
  const fallback = "No se pudo retirar el marcapáginas.";
  await clubAction(`/api/me/club-bookmarks/${rustId(bookmarkId, fallback)}`, options, "DELETE", undefined, fallback);
  return true;
}

// Crear un club devuelve su fila, como createReadingClub.
export async function createRustClub(club, options = {}) {
  const fallback = "No se pudo crear el club.";
  const data = await clubAction("/api/me/clubs", options, "POST", {
    name: club.name,
    description: club.description,
    visibility: club.visibility === "private" ? "private" : "public",
    book_id: club.bookId,
    chapter_count: club.chapterCount,
    next_meeting_at: club.nextMeetingAt || null,
  }, fallback);
  rustId(data.club?.id, fallback);
  return data.club;
}

export async function startRustClubReading(clubId, { bookId, chapterCount }, options = {}) {
  const fallback = "No se pudo empezar la nueva lectura del club.";
  const body = { book_id: bookId, chapter_count: chapterCount };
  const data = await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/start-reading`, options, "POST", body, fallback);
  return rustId(data.reading_id, fallback);
}

export async function finishRustClubReading(clubId, { nextBookId, chapterCount }, options = {}) {
  const fallback = "No se pudo cerrar la lectura del club.";
  const body = { next_book_id: nextBookId || null, chapter_count: chapterCount };
  const data = await clubAction(`/api/me/clubs/${rustId(clubId, fallback)}/finish-reading`, options, "POST", body, fallback);
  return rustId(data.reading_id, fallback);
}

// Inicio: la semana la marca el navegador porque depende de su zona horaria.
export async function fetchRustHome(weekStart, weekEnd, options = {}) {
  const fallback = "No se pudo cargar tu inicio lector.";
  const query = new URLSearchParams({ week_start: weekStart, week_end: weekEnd });
  const data = await call(`/api/me/home?${query}`, { ...options, fallback });
  if (data?.ok !== true || !data.context || !Array.isArray(data.weekly?.logs)
    || !Array.isArray(data.friendsReading) || !Array.isArray(data.feed) || !Array.isArray(data.clubs?.items)) {
    throw failure(fallback, 502);
  }
  return data;
}

export async function deleteRustBookReview(bookId, target = "all", options = {}) {
  const fallback = "No se pudo borrar tu opinión.";
  const query = new URLSearchParams({ target: String(target || "all") });
  const deleted = await call(`/api/me/reviews/${segment(bookId)}?${query}`, { ...options, method: "DELETE", fallback });
  return { ...(await fetchRustBookReviews(bookId, options)), message: deleted.message };
}
