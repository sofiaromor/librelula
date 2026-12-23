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

export const BOOKMARKS = [
  { id: "clasico", name: "Cinta clásica", how: "Para empezar" },
  { id: "gato", name: "Gato curioso", how: "Termina tu primer libro", goal: 1, count: finished },
  { id: "herbario", name: "Herbario", how: "Termina 10 libros", goal: 10, count: finished },
  { id: "torre", name: "Torre de libros", how: "Termina 50 libros", goal: 50, count: finished },
  { id: "luna", name: "Fases de la luna", how: "Lee 7 días seguidos", goal: 7, count: bestStreak },
  { id: "vidriera", name: "Vidriera", how: "Lee 30 días seguidos", goal: 30, count: bestStreak },
  { id: "pluma", name: "Pluma de tinta", how: "Escribe 5 reseñas", goal: 5, count: written },
  { id: "te", name: "Té y tertulia", how: "Participa en un club de lectura", club: true },
  { id: "vela", name: "Vela encendida", how: "Llega al final de una lectura de tu club", club: true },
];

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
    ...awarded.map((achievement) => ({ ...clubBookmark(achievement), club: true, goal: 0, current: 0, unlocked: true })),
  ];
}

// Une la copia local y la de la cuenta: manda la elección más reciente y lo
// conseguido se suma.
export function mergeBookmarkStates(...values) {
  const valid = values.filter((value) => value && typeof value === "object");
  const latest = valid.reduce((best, value) => (Number(value.at) || 0) > (Number(best?.at) || 0) ? value : best, null);
  return {
    chosen: resolveBookmark(latest?.chosen || DEFAULT_BOOKMARK),
    kept: [...new Set(valid.flatMap((value) => Array.isArray(value.kept) ? value.kept.map(String) : []))].slice(0, 40),
    at: Number(latest?.at) || 0,
  };
}

// El perfil trae como mucho 12: con la lista llena no se puede saber si falta.
export function lostClubBookmark(chosen, achievements = []) {
  return String(chosen?.id).startsWith("club:") && achievements.length < 12
    && !achievements.some((item) => `club:${item.id}` === chosen.id);
}
