import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import BookmarkArt from "./BookmarkArt.jsx";
import { BOOKMARK_GROUPS, SHOWCASE_LIMIT, bookmarkCollection, normalizeShowcase, showcaseItems } from "./lib/bookmarks.js";
import { unlockBookmarks } from "./lib/bookmarksStore.js";
import { celebrateReadingProgress } from "./lib/readingCelebration.js";
import useBookmarks from "./useBookmarks.js";
import "./BookmarkCollection.css";

const number = new Intl.NumberFormat("es-ES", { useGrouping: "always" });

function CollectionCard({ item, inUse, exposed, full, saving, onChoose, onExpose }) {
  const progress = item.goal > 1 ? `${number.format(item.current)} de ${number.format(item.goal)}` : "Por conseguir";
  return (
    <li className={`${item.unlocked ? "" : "is-locked"} ${inUse ? "is-chosen" : ""}`}>
      <BookmarkArt bookmark={item} />
      <strong>{item.name}</strong>
      <small>{item.how}</small>
      {item.unlocked ? (
        <div className="bookmarks-actions">
          <button type="button" aria-pressed={inUse} aria-label={`Usar ${item.name} en el libro`} onClick={() => onChoose(item)}>
            {inUse ? "En tu libro" : "Usar"}
          </button>
          <button
            type="button"
            className="is-expose"
            aria-pressed={exposed}
            aria-label={`Exponer ${item.name} en la vitrina`}
            disabled={saving || (full && !exposed)}
            onClick={() => onExpose(item.id)}
          >
            {exposed ? "Expuesto" : "Exponer"}
          </button>
        </div>
      ) : (
        <div className="bookmarks-goal">
          {item.goal > 1 ? <i aria-hidden="true"><b style={{ width: `${(item.current / item.goal) * 100}%` }} /></i> : null}
          <em>{progress}</em>
        </div>
      )}
    </li>
  );
}

function CollectionDialog({ items, chosen, notice, onChoose, exposed, saving, onExpose, onClose, previewBook }) {
  const closeRef = useRef(null);
  const unlocked = items.filter((item) => item.unlocked).length;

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
            <h2 id="bookmarks-title">Mis logros</h2>
            <p>Tienes {unlocked} de {items.length}. Usa uno como marcapáginas y expón hasta {SHOWCASE_LIMIT} en tu perfil.</p>
          </div>
          <button type="button" ref={closeRef} className="bookmarks-close" onClick={onClose} aria-label="Cerrar">×</button>
        </header>
        <div className="bookmarks-body">
          {BOOKMARK_GROUPS.map(({ title }) => (
            <section key={title}>
              <h3>{title}</h3>
              <ul className="bookmarks-grid">
                {items.filter((item) => item.group === title).map((item) => (
                  <CollectionCard
                    key={item.id}
                    item={item}
                    inUse={chosen === item.id}
                    exposed={exposed.includes(item.id)}
                    full={exposed.length >= SHOWCASE_LIMIT}
                    saving={saving}
                    onChoose={onChoose}
                    onExpose={onExpose}
                  />
                ))}
              </ul>
            </section>
          ))}
        </div>
        <footer>
          <p role="status">{notice || (exposed.length ? `En la vitrina: ${exposed.length} de ${SHOWCASE_LIMIT}` : "Si no eliges, la vitrina se llena sola con tus logros.")}</p>
          <button type="button" onClick={preview}>Ver en el libro</button>
        </footer>
      </section>
    </div>,
    document.body,
  );
}

export default function BookmarkCollection({ data, onShowcaseChange }) {
  const isOwner = Boolean(data.isOwner);
  const { state, notice, choose } = useBookmarks(isOwner);
  const [open, setOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const close = useCallback(() => setOpen(false), []);
  const items = bookmarkCollection(data, isOwner ? state?.kept : []);
  const saved = normalizeShowcase(data.profile?.profile_visual_settings?.showcase);
  const shown = showcaseItems(items, saved);
  // Solo cuentan los que siguen existiendo: uno de club retirado deja hueco.
  const exposed = saved.filter((id) => items.some((item) => item.id === id));
  const unlocked = Math.max(items.filter((item) => item.unlocked).length, shown.length);
  const pending = isOwner && state
    ? items.filter((item) => item.unlocked && !item.id.startsWith("club:") && item.id !== "clasico" && !state.kept.includes(item.id)).map((item) => item.id).join(",")
    : "";

  // Lo conseguido se anota para que no se pierda, por ejemplo al romper la racha.
  useEffect(() => {
    if (pending) unlockBookmarks(pending.split(","));
  }, [pending]);

  async function toggleExposed(id) {
    setSaving(true);
    setError("");
    try {
      await onShowcaseChange?.(exposed.includes(id) ? exposed.filter((item) => item !== id) : [...exposed, id]);
    } catch (reason) {
      setError(reason?.message || "No se pudo guardar la vitrina.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <article className="bookmarks-showcase" aria-labelledby="bookmarks-showcase-title">
      <header>
        <div>
          <h2 id="bookmarks-showcase-title">Vitrina de logros</h2>
          <p>{unlocked} de {items.length} conseguidos</p>
        </div>
        {isOwner ? <button type="button" onClick={() => setOpen(true)}>Ver todos y elegir</button> : null}
      </header>
      <ul>
        {shown.map((item) => (
          <li key={item.id}>
            <BookmarkArt bookmark={item} />
            <strong>{item.name}</strong>
            <small>{item.how}</small>
          </li>
        ))}
      </ul>
      {open ? (
        <CollectionDialog
          items={items}
          chosen={state?.chosen.id}
          notice={error || notice}
          onChoose={choose}
          exposed={exposed}
          saving={saving}
          onExpose={toggleExposed}
          onClose={close}
          previewBook={data.currentReadingBooks?.[0]}
        />
      ) : null}
    </article>
  );
}
