import test from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

import { fetchAllRows } from "../src/lib/fetchAllRows.js";

// Imita a PostgREST: filtra, ordena y nunca devuelve más de `cap` filas.
function fakeSupabase(tables, { cap = 1000, failOnRequest = 0 } = {}) {
  const log = [];
  return {
    log,
    auth: {
      getUser: async () => ({ data: { user: { id: "admin" } }, error: null }),
      getSession: async () => ({ data: { session: { user: { id: "admin" } } }, error: null }),
    },
    from(table) {
      let rows = [...(tables[table] || [])];
      let max = cap;
      let single = false;
      const query = {
        select: () => query,
        eq: (column, value) => { rows = rows.filter((row) => row[column] === value); return query; },
        gt: (column, value) => { rows = rows.filter((row) => row[column] > value); return query; },
        order: (column) => { rows.sort((a, b) => (a[column] < b[column] ? -1 : 1)); return query; },
        limit: (count) => { max = Math.min(cap, count); return query; },
        single: () => { single = true; return query; },
        maybeSingle: () => { single = true; return query; },
        insert: () => { throw new Error(`No debería escribir en ${table}`); },
        then(resolve, reject) {
          log.push(table);
          const result = log.length === failOnRequest
            ? { data: null, error: { message: "sin conexión" } }
            : { data: single ? rows[0] || null : rows.slice(0, max), error: null };
          return Promise.resolve(result).then(resolve, reject);
        },
      };
      return query;
    },
  };
}

const id = (index) => String(index).padStart(6, "0");
const books = Array.from({ length: 2300 }, (_, index) => ({
  id: id(index),
  title: `Título ${id(index)}`,
  author: "Autora de prueba",
  isbn: null,
}));

test("reads every row when the table exceeds the server limit", async () => {
  const { data, error } = await fetchAllRows(fakeSupabase({ books }), "books", "id");
  assert.equal(error, null);
  assert.deepEqual(data.map((row) => row.id), books.map((row) => row.id));
});

test("does not stop early if the server limit is lower than requested", async () => {
  const { data } = await fetchAllRows(fakeSupabase({ books }, { cap: 400 }), "books", "id");
  assert.equal(data.length, books.length);
});

test("returns the error instead of a partial catalogue", async () => {
  const result = await fetchAllRows(fakeSupabase({ books }, { failOnRequest: 2 }), "books", "id");
  assert.equal(result.data, null);
  assert.equal(result.error.message, "sin conexión");
});

test("the importer recognises works and editions beyond the first 1,000 rows", async () => {
  const last = books.at(-1);
  const editions = books.map((book, index) => ({
    id: book.id,
    book_id: book.id,
    title: book.title,
    isbn: index === 2299 ? "9788408163435" : null,
  }));
  globalThis.fakeSupabase = fakeSupabase({
    books,
    book_editions: editions,
    profiles: [{ id: "admin", is_admin: true }],
  });
  registerHooks({
    load(url, context, nextLoad) {
      return url.endsWith("/lib/supabase.js")
        ? { format: "module", shortCircuit: true, source: "export const supabase = globalThis.fakeSupabase;" }
        : nextLoad(url, context);
    },
  });
  const api = await import("../src/lib/createBookApi.ts");

  const { items } = await api.previewExternalCatalogBooks([
    { row_id: "isbn", title: "Otro nombre", author: "Otra", isbn: "9788408163435" },
    { row_id: "obra", title: books[1700].title, author: "Autora de prueba" },
    { row_id: "nueva", title: "Una novela inédita", author: "Nadie" },
  ]);
  assert.equal(items[0].status, "existing_edition");
  assert.equal(items[0].matched_book_id, last.id);
  assert.notEqual(items[1].status, "new_work");
  assert.equal(items[1].matched_book_id, books[1700].id);
  assert.equal(items[2].status, "new_work");

  const imported = await api.importExternalCatalogBook({
    title: last.title, author: last.author, isbn: "9788408163435",
  });
  assert.equal(imported.already_exists, true);
  assert.equal(imported.book.id, last.id);
});
