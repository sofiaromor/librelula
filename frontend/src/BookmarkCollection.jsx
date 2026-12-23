import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import BookmarkArt from "./BookmarkArt.jsx";
import { bookmarkCollection } from "./lib/bookmarks.js";
import { unlockBookmarks } from "./lib/bookmarksStore.js";
import { celebrateReadingProgress } from "./lib/readingCelebration.js";
import useBookmarks from "./useBookmarks.js";
import "./BookmarkCollection.css";

function CollectionDialog({ items, chosen, notice, onChoose, onClose, previewBook }) {
  const closeRef = useRef(null);

  useEffect(() => {
    const previousFocus = document.activeElement;
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    closeRef.current?.focus();
    const onKey = (event) => { if (event.key === "Escape") onClose(); };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      document.body.style.overflow = previousOverflow;
      previousFocus?.focus?.();
    };
  }, [onClose]);

  function preview() {
    const progress = Number(previewBook?.progress) || 45;
    celebrateReadingProgress({ book: previewBook || {}, previous: Math.max(0, progress - 12), progress });
  }

  return createPortal(
    <div className="bookmarks-overlay" onClick={(event) => { if (event.target === event.currentTarget) onClose(); }}>
      <section className="bookmarks-dialog" role="dialog" aria-modal="true" aria-labelledby="bookmarks-title">
        <header>
          <div>
            <h2 id="bookmarks-title">Mis marcapáginas</h2>
            <p>El que elijas aparecerá en tu libro al guardar el progreso.</p>
          </div>
          <button type="button" ref={closeRef} className="bookmarks-close" onClick={onClose} aria-label="Cerrar">×</button>
        </header>
        <ul className="bookmarks-grid">
          {items.map((item) => {
            const inUse = chosen === item.id;
            return (
              <li key={item.id} className={`${item.unlocked ? "" : "is-locked"} ${inUse ? "is-chosen" : ""}`}>
                <button type="button" disabled={!item.unlocked} aria-pressed={inUse} onClick={() => onChoose(item)}>
                  <BookmarkArt bookmark={item} />
                  <strong>{item.name}</strong>
                  <small>{item.how}</small>
                  <em>
                    {inUse ? "En uso" : item.unlocked ? "Usar"
                      : item.goal > 1 ? `${item.current} de ${item.goal}` : "Por conseguir"}
                  </em>
                </button>
              </li>
            );
          })}
        </ul>
        <footer>
          <p role="status">{notice}</p>
          <button type="button" onClick={preview}>Ver en el libro</button>
        </footer>
      </section>
    </div>,
    document.body,
  );
}

export default function BookmarkCollection({ data }) {
  const isOwner = Boolean(data.isOwner);
  const { state, notice, choose } = useBookmarks(isOwner);
  const [open, setOpen] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  const items = bookmarkCollection(data, isOwner ? state?.kept : []);
  const unlocked = items.filter((item) => item.unlocked);
  const pending = isOwner && state
    ? unlocked.filter((item) => !item.id.startsWith("club:") && item.id !== "clasico" && !state.kept.includes(item.id)).map((item) => item.id).join(",")
    : "";

  // Lo conseguido se anota para que no se pierda, por ejemplo al romper la racha.
  useEffect(() => {
    if (pending) unlockBookmarks(pending.split(","));
  }, [pending]);

  const chosen = state?.chosen;
  // Los del perfil muestran primero el que se usa y después los más difíciles.
  const shown = [...unlocked].reverse().sort((a, b) => Number(b.id === chosen?.id) - Number(a.id === chosen?.id)).slice(0, 5);

  return (
    <div className="bookmarks-summary">
      <div className="bookmarks-row">
        {shown.map((item) => (
          <span key={item.id} className={item.id === chosen?.id ? "is-chosen" : ""} title={item.name}>
            <BookmarkArt bookmark={item} />
          </span>
        ))}
      </div>
      <p>
        {isOwner && chosen ? <><strong>{chosen.name}</strong> en uso · </> : null}
        {unlocked.length} de {items.length} conseguidos
      </p>
      {isOwner ? <button type="button" className="profile-text-action" onClick={() => setOpen(true)}>Elegir marcapáginas →</button> : null}
      {open ? (
        <CollectionDialog items={items} chosen={chosen?.id} notice={notice} onChoose={choose} onClose={close} previewBook={data.currentReadingBooks?.[0]} />
      ) : null}
    </div>
  );
}
