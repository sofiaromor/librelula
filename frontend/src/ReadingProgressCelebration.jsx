import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import BookmarkArt from "./BookmarkArt.jsx";
import BookFaceTexture from "./BookFaceTexture.jsx";
import { bookImageUrl, resolveBookVisual } from "./lib/book3dGeometry.js";
import useBook3DColor from "./useBook3DColor.js";
import { READING_CELEBRATION_EVENT, leavesForAdvance } from "./lib/readingCelebration.js";
import { BOOKMARKS_EVENT, checkBookmarks, chooseBookmark, loadBookmarks } from "./lib/bookmarksStore.js";
import "./BookmarkCollection.css";
import "./ReadingProgressCelebration.css";

const DURATION_MS = 4900;
const STILL_DURATION_MS = 1900;
const NOTICE_MS = 9000;

// Trayectorias fijas: abanico hacia arriba, con tamaños y tonos alternos.
const STARS = Array.from({ length: 16 }, (_, index) => {
  const angle = (-170 + (index * 160) / 15) * (Math.PI / 180);
  const reach = 105 + ((index * 37) % 75);
  return {
    "--x": `${Math.round(Math.cos(angle) * reach)}px`,
    "--y": `${Math.round(Math.sin(angle) * reach)}px`,
    "--size": `${12 + ((index * 7) % 13)}px`,
    "--delay": `${((index * 5) % 8) * 0.045}s`,
    "--spin": `${index % 2 ? "-" : ""}${70 + index * 9}deg`,
  };
});

function Celebration({ book, previous, progress, bookmark, onDone }) {
  const [still] = useState(() => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false);
  const visual = resolveBookVisual(book, null);
  const { cloth, ink } = useBook3DColor(book, null, visual);
  const cover = visual.front_quad ? visual.product_image_url : bookImageUrl(book.cover);
  const leaves = leavesForAdvance(previous, progress);

  useEffect(() => {
    const timer = setTimeout(onDone, still ? STILL_DURATION_MS : DURATION_MS);
    // En captura: Escape salta la animación sin cerrar el panel que haya debajo.
    const onKey = (event) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopImmediatePropagation();
      onDone();
    };
    window.addEventListener("keydown", onKey, true);
    return () => { clearTimeout(timer); window.removeEventListener("keydown", onKey, true); };
  }, [onDone, still]);

  return (
    <div
      className={`reading-celebration ${still ? "is-still" : ""}`}
      style={{ "--cloth": cloth, "--ink": ink, "--from": previous / 100, "--to": progress / 100 }}
      onClick={onDone}
    >
      <div className="rc-stage" aria-hidden="true">
        <div className="rc-book">
          <span className="rc-back" />
          <span className="rc-spine" />
          <span className="rc-edge rc-edge-bottom" />
          <span className="rc-edge rc-edge-right" />
          <span className="rc-paper rc-block" />
          <span className="rc-ribbon"><BookmarkArt bookmark={bookmark} /></span>
          {Array.from({ length: leaves }, (_, index) => (
            <span
              className="rc-leaf"
              key={index}
              style={{ "--z": `${(leaves - index) * 0.6}px`, "--delay": `${0.95 + (index * 0.9) / leaves}s` }}
            >
              <span className="rc-paper" />
              <span className="rc-paper rc-verso" />
            </span>
          ))}
          <span className="rc-cover">
            <span className="rc-front">
              {cover
                ? <BookFaceTexture src={cover} quad={visual.front_quad} />
                : <b>{book.title || "Tu lectura"}</b>}
            </span>
            <span className="rc-paper rc-verso rc-endpaper" />
          </span>
        </div>
        <div className="rc-stars">
          {STARS.map((style, index) => <i key={index} style={style} />)}
        </div>
      </div>
      <div className="rc-caption" role="status">
        <strong>{progress >= 100 ? "¡Libro terminado!" : `Vas por el ${progress} %`}</strong>
        {book.title ? <span>{book.title}</span> : null}
        <i className="rc-meter" aria-hidden="true"><b /></i>
      </div>
    </div>
  );
}

function BookmarkNotice({ items, onClose }) {
  const [first, ...rest] = items;

  useEffect(() => {
    const timer = setTimeout(onClose, NOTICE_MS);
    return () => clearTimeout(timer);
  }, [items, onClose]);

  return (
    <aside className="bookmark-toast" role="status">
      <BookmarkArt bookmark={first} />
      <div>
        <small>{rest.length ? `${items.length} marcapáginas nuevos` : "Marcapáginas nuevo"}</small>
        <strong>{first.name}</strong>
        <small>{rest.length ? "Los tienes todos en tu perfil" : first.how}</small>
      </div>
      <button type="button" onClick={() => { chooseBookmark(first); onClose(); }}>Usar</button>
      <button type="button" className="bookmark-toast-close" aria-label="Cerrar aviso" onClick={onClose}>×</button>
    </aside>
  );
}

export default function ReadingProgressCelebration() {
  const [current, setCurrent] = useState(null);
  const [earned, setEarned] = useState([]);
  const clearEarned = useCallback(() => setEarned([]), []);
  const doneRef = useRef(null);

  const finish = useCallback(() => {
    doneRef.current?.();
    doneRef.current = null;
    setCurrent(null);
  }, []);

  useEffect(() => {
    let count = 0;
    function onAdvance(event) {
      event.preventDefault();
      doneRef.current?.(); // Si llega otro avance, el anterior termina ya.
      doneRef.current = event.detail.done;
      count += 1;
      const key = count;
      loadBookmarks().then(({ chosen }) => {
        // Si entretanto llega otro avance, solo se anima el último.
        if (key === count) setCurrent({ ...event.detail, bookmark: chosen, key });
      });
      if (event.detail.saved) checkBookmarks();
    }
    const onEarned = (event) => setEarned((items) => [...event.detail, ...items]);
    window.addEventListener(READING_CELEBRATION_EVENT, onAdvance);
    window.addEventListener(BOOKMARKS_EVENT, onEarned);
    return () => {
      count += 1;
      window.removeEventListener(BOOKMARKS_EVENT, onEarned);
      window.removeEventListener(READING_CELEBRATION_EVENT, onAdvance);
      doneRef.current?.();
      doneRef.current = null;
    };
  }, []);

  // El aviso espera a que termine la animación.
  if (!current) return earned.length ? createPortal(<BookmarkNotice items={earned} onClose={clearEarned} />, document.body) : null;
  return createPortal(
    <Celebration key={current.key} book={current.book} previous={current.previous} progress={current.progress} bookmark={current.bookmark} onDone={finish} />,
    document.body,
  );
}
