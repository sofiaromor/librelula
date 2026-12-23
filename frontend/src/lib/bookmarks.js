// Catálogo de marcapáginas y reglas para conseguirlos. Sin red ni pantalla:
// todo se deduce de los datos que ya trae el perfil lector.
export const DEFAULT_BOOKMARK = "clasico";

const written = (overview) => (overview?.shelfBooks || []).filter((book) => String(book.notes || "").trim()).length;
const finished = (overview) => Number(overview?.shelfCounts?.completed) || 0;

export function bestStreak(overview) {
  let best = Number(overview?.streak) || 0;
  let run = 0;
  for (const day of overview?.activityDays || []) {
    run = Number(day.points) > 0 ? run + 1 : 0;
    best = Math.max(best, run);
  }
  return best;
}

const readBooks = (overview) => (overview?.shelfBooks || []).filter((book) => book.status === "completed");
const genresOf = (book) => String(book.genre || "").replace(/[[\]"]/g, "").split(/[,;|]+/)
  .map((genre) => genre.trim().toLowerCase()).filter(Boolean);
const inGenre = (...names) => (overview) => readBooks(overview)
  .filter((book) => genresOf(book).some((genre) => names.includes(genre))).length;
const distinct = (values) => new Set(values.filter(Boolean)).size;

function longestSaga(overview) {
  const counts = new Map();
  for (const book of readBooks(overview)) {
    const saga = String(book.saga_name || "").trim().toLowerCase();
    if (saga) counts.set(saga, (counts.get(saga) || 0) + 1);
  }
  return Math.max(0, ...counts.values());
}

// En cada grupo, de más fácil a más difícil.
export const BOOKMARK_GROUPS = [
  { title: "Lectura", items: [
    { id: "clasico", name: "Cinta clásica", how: "Para empezar" },
    { id: "gato", name: "Gato curioso", how: "Termina tu primer libro", goal: 1, count: finished },
    { id: "herbario", name: "Herbario", how: "Termina 10 libros", goal: 10, count: finished },
    { id: "torre", name: "Torre de libros", how: "Termina 50 libros", goal: 50, count: finished },
    { id: "buho", name: "Búho sabio", how: "Termina 100 libros", goal: 100, count: finished },
    { id: "ballena", name: "Gran ballena", how: "Termina un libro de 600 páginas o más", goal: 1,
      count: (overview) => readBooks(overview).filter((book) => Number(book.pages) >= 600).length },
    { id: "faro", name: "Faro", how: "Suma 10.000 páginas leídas", goal: 10000, count: (overview) => Number(overview?.stats?.pages_read) || 0 },
    { id: "corona", name: "Corona de saga", how: "Termina 3 libros de una misma saga", goal: 3, count: longestSaga },
  ] },
  { title: "Géneros", items: [
    { id: "rosa", name: "Rosa eterna", how: "Termina 5 libros de romance", goal: 5, count: inGenre("romance", "novela erótica") },
    { id: "lupa", name: "Lupa de detective", how: "Termina 5 libros de misterio o novela negra", goal: 5,
      count: inGenre("misterio", "thriller", "suspense", "novela policíaca", "novela negra", "espionaje") },
    { id: "dragon", name: "Dragón de tinta", how: "Termina 5 libros de fantasía", goal: 5, count: inGenre("fantasía", "narrativa fantástica") },
    { id: "cohete", name: "Rumbo a las estrellas", how: "Termina 3 libros de ciencia ficción", goal: 3, count: inGenre("ciencia ficción", "distopía") },
    { id: "fantasma", name: "Fantasma lector", how: "Termina 3 libros de terror", goal: 3, count: inGenre("terror", "paranormal") },
    { id: "brujula", name: "Brújula", how: "Lee 5 géneros distintos", goal: 5,
      count: (overview) => distinct(readBooks(overview).flatMap(genresOf)) },
    { id: "zorro", name: "Zorro explorador", how: "Lee a 15 autores distintos", goal: 15,
      count: (overview) => distinct(readBooks(overview).map((book) => String(book.author || "").trim().toLowerCase())) },
  ] },
  { title: "Constancia", items: [
    { id: "pluma", name: "Pluma de tinta", how: "Escribe 5 reseñas", goal: 5, count: written },
    { id: "constelacion", name: "Constelación", how: "Puntúa 25 libros", goal: 25,
      count: (overview) => (overview?.shelfBooks || []).filter((book) => Number(book.score) > 0).length },
    { id: "luna", name: "Fases de la luna", how: "Lee 7 días seguidos", goal: 7, count: bestStreak },
    { id: "vidriera", name: "Vidriera", how: "Lee 30 días seguidos", goal: 30, count: bestStreak },
  ] },
  { title: "Clubes", items: [
    { id: "te", name: "Té y tertulia", how: "Participa en un club de lectura" },
    { id: "vela", name: "Vela encendida", how: "Llega al final de una lectura de tu club" },
  ] },
];

export const BOOKMARKS = BOOKMARK_GROUPS.flatMap((group) => group.items.map((item) => ({ ...item, group: group.title })));

const BY_ID = new Map(BOOKMARKS.map((item) => [item.id, item]));

export function clubBookmark(achievement, clubName = "") {
  return {
    id: `club:${achievement.id}`,
    name: String(achievement.label || "Marcapáginas del club").slice(0, 80),
    how: String(clubName || achievement.club?.name || "Club de lectura").slice(0, 80),
  };
}

// Lo que se guarda puede venir de una versión anterior: solo sale algo pintable.
export function resolveBookmark(value) {
  const id = String(value?.id || value || "");
  if (/^club:\d+$/.test(id)) {
    return { id, name: String(value?.name || "Marcapáginas del club").slice(0, 80), how: String(value?.how || "").slice(0, 80) };
  }
  const known = BY_ID.get(id) || BY_ID.get(DEFAULT_BOOKMARK);
  return { id: known.id, name: known.name, how: known.how };
}

// `kept` son los ya conseguidos: una racha rota no quita su marcapáginas.
export function bookmarkCollection(overview, kept = []) {
  const keptIds = new Set(kept);
  const awarded = overview?.clubAchievements || [];
  return [
    ...BOOKMARKS.map(({ count, goal = 0, ...item }) => {
      const current = count ? Math.min(goal, count(overview)) : 0;
      const unlocked = item.id === DEFAULT_BOOKMARK || keptIds.has(item.id)
        || (count ? current >= goal : item.id === "te" && awarded.length > 0);
      return { ...item, goal, current, unlocked };
    }),
    ...awarded.map((achievement) => ({ ...clubBookmark(achievement), group: "Clubes", goal: 0, current: 0, unlocked: true })),
  ];
}

// Une la copia local y la de la cuenta: manda la elección más reciente y lo
// conseguido se suma.
export function mergeBookmarkStates(...values) {
  const valid = values.filter((value) => value && typeof value === "object");
  const latest = valid.reduce((best, value) => (Number(value.at) || 0) > (Number(best?.at) || 0) ? value : best, null);
  return {
    chosen: resolveBookmark(latest?.chosen || DEFAULT_BOOKMARK),
    kept: [...new Set(valid.flatMap((value) => Array.isArray(value.kept) ? value.kept.map(String) : []))].slice(0, 60),
    at: Number(latest?.at) || 0,
  };
}

// El perfil trae como mucho 12: con la lista llena no se puede saber si falta.
export function lostClubBookmark(chosen, achievements = []) {
  return String(chosen?.id).startsWith("club:") && achievements.length < 12
    && !achievements.some((item) => `club:${item.id}` === chosen.id);
}

export const SHOWCASE_LIMIT = 5;

// Mismos límites que `showcase` en rust/src/profile.rs.
export function normalizeShowcase(value) {
  if (!Array.isArray(value)) return [];
  return [...new Set(value.filter((id) => typeof id === "string" && /^(?:club:[0-9]{1,18}|[a-z]{2,20})$/.test(id)))].slice(0, SHOWCASE_LIMIT);
}

// Lo expuesto en el perfil. Quien visita no ve los conseguidos que se guardan en
// la cuenta, así que para los de catálogo vale la elección de su dueña; los de
// club tienen que seguir concedidos. Sin elegir nada, los últimos de la lista.
export function showcaseItems(items, showcase = []) {
  const byId = new Map(items.map((item) => [item.id, item]));
  const picked = normalizeShowcase(showcase).map((id) => byId.get(id)).filter(Boolean);
  if (picked.length) return picked;
  return items.filter((item) => item.unlocked).reverse().slice(0, SHOWCASE_LIMIT);
}
