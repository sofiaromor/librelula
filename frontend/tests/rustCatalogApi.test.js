import test from "node:test";
import assert from "node:assert/strict";
import { fetchRustCatalogFilterOptions } from "../src/lib/rustCatalogApi.js";

test("Rust filters keep the original years and genre-count contract", async () => {
  const expected = { ok: true, years: ["2026", "2025"], genre_counts: { Fantasía: 8 } };
  const result = await fetchRustCatalogFilterOptions(async (url, options) => {
    assert.equal(url, "/api/catalog/filters");
    assert.equal(options.headers.Accept, "application/json");
    return new Response(JSON.stringify(expected), { status: 200 });
  });
  assert.deepEqual(result, expected);
});

test("failed or malformed Rust filters are errors, never a silently empty catalog", async () => {
  for (const response of [
    new Response("upstream implementation details", { status: 502 }),
    new Response("not json", { status: 200 }),
    new Response(JSON.stringify({ ok: true, years: "2026", genre_counts: {} }), { status: 200 }),
  ]) {
    await assert.rejects(() => fetchRustCatalogFilterOptions(async () => response), /No se pudieron obtener los filtros del catálogo/);
  }
});
