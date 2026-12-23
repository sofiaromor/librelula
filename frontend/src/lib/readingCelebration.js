// Avisa al anfitrión global (ReadingProgressCelebration) de que se ha guardado
// un avance. Vive fuera de las pantallas para que la animación no se corte
// aunque la página recargue sus datos justo después de guardar.
export const READING_CELEBRATION_EVENT = "librelula:avance-lectura";

const LEAF_MIN = 3;
const LEAF_MAX = 7;

export function cleanPercent(value) {
  const number = Number(value);
  return Number.isFinite(number) ? Math.max(0, Math.min(100, Math.round(number))) : 0;
}

// Cuanto mayor es el avance, más hojas pasan.
export function leavesForAdvance(previous, progress) {
  const delta = Math.max(0, cleanPercent(progress) - cleanPercent(previous));
  return Math.min(LEAF_MAX, LEAF_MIN + Math.floor(delta / 8));
}

// Devuelve una promesa que se resuelve cuando la animación termina o se salta.
// `saved` indica un avance real, que puede traer marcapáginas nuevos.
// Si no hay nadie escuchando se resuelve al momento: nunca bloquea el guardado.
export function celebrateReadingProgress({ book, previous = 0, progress = 0, saved = false }, target = globalThis.window) {
  if (!target?.dispatchEvent) return Promise.resolve();
  return new Promise((resolve) => {
    const event = new CustomEvent(READING_CELEBRATION_EVENT, {
      cancelable: true,
      detail: { book: book || {}, previous: cleanPercent(previous), progress: cleanPercent(progress), saved, done: resolve },
    });
    if (target.dispatchEvent(event)) resolve();
  });
}
