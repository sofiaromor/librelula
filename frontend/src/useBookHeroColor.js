import { useEffect, useState } from "react";
import { normalizeHeroColor, resolveBookHeroColor } from "./heroColor.js";

export default function useBookHeroColor(book, coverSource) {
  const storedColor = book?.hero_color || book?.heroColor;
  const key = JSON.stringify([book?.id, coverSource, storedColor]);
  const [resolved, setResolved] = useState(null);

  useEffect(() => {
    let cancelled = false;
    resolveBookHeroColor(coverSource, storedColor).then((color) => {
      if (!cancelled) setResolved({ key, color });
    });
    return () => { cancelled = true; };
  }, [coverSource, storedColor, key]);

  // A previous book's color must never leak while the next cover is loading.
  return resolved?.key === key ? resolved.color : normalizeHeroColor(storedColor);
}
