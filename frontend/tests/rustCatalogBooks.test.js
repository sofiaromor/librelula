import test from "node:test";
import assert from "node:assert/strict";
import * as rustCatalog from "../src/lib/rustCatalogApi.js";

const page = {
  ok: true,
  books: [{ id: "test-book", title: "Prueba", author: "Autora", synopsis: "Sinopsis", pdf_file: "test.pdf", epub_file: "test.epub" }],
  page: 3, page_size: 2, total: 5, total_pages: 3,
};

test("Rust catalog preserves original filters, pagination and metadata", async () => {
  const result = await rustCatalog.fetchRustCatalogBooks({
    page: "3", pageSize: 2, search: " mar ", genres: [" Fantasía ", "Romance"],
    genreMode: "all", year: " 2026 ", bookId: " book-42 ",
  }, async (url, options) => {
    const parsed = new URL(url, "https://example.test");
    assert.equal(parsed.pathname, "/api/catalog/books");
    assert.deepEqual(Object.fromEntries(parsed.searchParams), {
      page: "3", page_size: "2", search: "mar", genres: "Fantasía|Romance",
      genre_mode: "all", year: "2026", book_id: "book-42",
    });
    assert.equal(options.headers.Accept, "application/json");
    return new Response(JSON.stringify(page));
  });
  assert.deepEqual(result, page);
});

test("Rust catalog errors and malformed pages never look like an empty successful catalog", async () => {
  const invalid = [
    new Response("provider private details", { status: 502 }),
    new Response(JSON.stringify(page), { status: 500 }),
    new Response("not json"),
    ...[
      {}, { ...page, ok: false }, { ...page, books: {} },
      { ...page, total: -1 }, { ...page, total: "5" }, { ...page, total: 1.5 },
      { ...page, page: 0 }, { ...page, page_size: 0 }, { ...page, total_pages: 99 },
      { ...page, books: [null] }, { ...page, books: [{ id: "test" }] },
    ].map((data) => new Response(JSON.stringify(data))),
  ];
  for (const response of invalid) {
    await assert.rejects(() => rustCatalog.fetchRustCatalogBooks({ page: 3, pageSize: 2 }, async () => response),
      { message: "No se pudieron obtener los libros." });
  }
  await assert.rejects(() => rustCatalog.fetchRustCatalogBooks({}, async () => { throw new Error("private network details"); }),
    { message: "No se pudieron obtener los libros." });
});
