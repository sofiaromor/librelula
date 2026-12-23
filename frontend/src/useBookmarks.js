import { useCallback, useEffect, useState } from "react";
import { BOOKMARKS_CHANGE_EVENT, chooseBookmark, loadBookmarks } from "./lib/bookmarksStore.js";

// Elegido y conseguidos de la lectora con sesión.
export default function useBookmarks(active = true) {
  const [state, setState] = useState(null);
  const [notice, setNotice] = useState("");

  useEffect(() => {
    if (!active) return undefined;
    let cancelled = false;
    loadBookmarks().then((value) => { if (!cancelled) setState(value); });
    const onChange = (event) => setState(event.detail);
    window.addEventListener(BOOKMARKS_CHANGE_EVENT, onChange);
    return () => { cancelled = true; window.removeEventListener(BOOKMARKS_CHANGE_EVENT, onChange); };
  }, [active]);

  const choose = useCallback(async (bookmark) => {
    const { synced } = await chooseBookmark(bookmark);
    setNotice(synced ? "" : "Guardado solo en este dispositivo: no se pudo guardar en tu cuenta.");
  }, []);

  return { state, notice, choose };
}
