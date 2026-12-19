export async function fetchRustCatalogBooks({
  page = 1, pageSize = 24, search = "", genres = [], genreMode = "any", year = "", bookId = "",
} = {}, fetchImpl = globalThis.fetch) {
  const params = new URLSearchParams({
    page: String(Math.max(1, Number.parseInt(page, 10) || 1)),
    page_size: String(Math.min(60, Math.max(1, Number.parseInt(pageSize, 10) || 24))),
    search: String(search || "").trim(),
    genres: (Array.isArray(genres) ? genres : [])
      .map((genre) => String(genre || "").trim()).filter(Boolean).slice(0, 8).join("|"),
    genre_mode: genreMode === "all" ? "all" : "any",
    year: String(year || "").trim(),
    book_id: String(bookId || "").trim(),
  });
  try {
    const response = await fetchImpl(`/api/catalog/books?${params}`, {
      headers: { Accept: "application/json" },
    });
    if (!response.ok) throw new Error("Unavailable catalog service");
    const data = await response.json();
    if (data?.ok !== true || !Array.isArray(data.books)
      || !Number.isSafeInteger(data.total) || data.total < 0
      || data.page !== Number(params.get("page"))
      || data.page_size !== Number(params.get("page_size"))
      || data.total_pages !== Math.ceil(data.total / data.page_size)
      || data.books.some((book) => !book || typeof book.id !== "string"
        || typeof book.title !== "string" || typeof book.author !== "string")) {
      throw new Error("Invalid catalog response");
    }
    return data;
  } catch {
    throw new Error("No se pudieron obtener los libros.");
  }
}

export async function fetchRustCatalogFilterOptions(fetchImpl = globalThis.fetch) {
  try {
    const response = await fetchImpl("/api/catalog/filters", {
      headers: { Accept: "application/json" },
    });
    if (!response.ok) throw new Error("Unavailable filter service");
    const data = await response.json();
    if (data?.ok !== true || !Array.isArray(data.years)
      || !data.genre_counts || typeof data.genre_counts !== "object"
      || Array.isArray(data.genre_counts)) {
      throw new Error("Invalid filter response");
    }
    return { ok: true, years: data.years, genre_counts: data.genre_counts };
  } catch {
    throw new Error("No se pudieron obtener los filtros del catálogo.");
  }
}
