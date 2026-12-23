// Última copia de «Continúa leyendo» en este dispositivo. Inicio la enseña al
// instante y la sustituye cuando responde Supabase. Solo guarda las lecturas de
// la propia persona, nunca la actividad de otras, y se borra al cerrar sesión.
const KEY = "librelula:home-reading-last:v1";
const MAX_AGE = 30 * 24 * 60 * 60_000;

function storage() {
  try {
    return globalThis.localStorage || null;
  } catch {
    return null;
  }
}

export function saveHomeReadingCopy(data, store = storage()) {
  const userId = data?.profile?.id;
  if (!userId || !Array.isArray(data.currentReadingBooks)) return;
  // El correo no hace falta para pintar Inicio.
  const profile = { id: userId, username: data.profile.username };
  try {
    store?.setItem(KEY, JSON.stringify({
      savedAt: Date.now(),
      data: { ...data, profile },
    }));
  } catch {
    // Sin espacio o bloqueado: Inicio carga como siempre.
  }
}

export function readHomeReadingCopy(userId, store = storage()) {
  try {
    const saved = JSON.parse(store?.getItem(KEY) || "null");
    const valid = userId
      && String(saved?.data?.profile?.id) === String(userId)
      && Array.isArray(saved.data.currentReadingBooks)
      && Date.now() - Number(saved.savedAt) < MAX_AGE;
    return valid ? saved.data : null;
  } catch {
    return null;
  }
}

export function clearHomeReadingCopy(store = storage()) {
  try {
    store?.removeItem(KEY);
  } catch {
    // La limpieza no debe bloquear el cierre de sesión.
  }
}
