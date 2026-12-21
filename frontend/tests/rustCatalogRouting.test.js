import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";

// Compile the actual catalogApi module in memory. Only the existing external
// services are test doubles; the flag, routing and Rust adapter are real code.
async function catalogModule(enabled) {
  const entry = fileURLToPath(new URL("../src/lib/catalogApi.js", import.meta.url));
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_CATALOG_BOOKS": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "catalog-routing-test-services",
      enforce: "pre",
      resolveId(source, importer) {
        if (importer?.replaceAll("\\", "/") !== entry.replaceAll("\\", "/")) return null;
        if (["./supabase.js", "./profileApi.js", "./sagaIdentity.js"].includes(source)) return `\0catalog-test:${source}`;
        return null;
      },
      load(id) {
        if (id === "\0catalog-test:./supabase.js") return "export const supabase = { rpc: (...args) => globalThis.__catalogTestRpc(...args) };";
        if (id === "\0catalog-test:./profileApi.js") return "export const invalidateHomeReadingSnapshot = () => {};";
        if (id === "\0catalog-test:./sagaIdentity.js") return "export const getSagaSearchCandidates = () => [];";
        return null;
      },
    }],
    build: { write: false, minify: false, lib: { entry, formats: ["es"] } },
  });
  const outputs = (Array.isArray(result) ? result : [result]).flatMap((output) => output.output);
  const chunk = outputs.find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=librelula-catalog-routing-test.mjs`).toString("base64")}`);
}

test("the opt-in build routes the original catalog through Rust", async () => {
  const originalFetch = globalThis.fetch;
  try {
    globalThis.__catalogTestRpc = () => { throw new Error("Original RPC must not run in the Rust build"); };
    let called = false;
    globalThis.fetch = async (url) => {
      assert.equal(new URL(url, "https://example.test").pathname, "/api/catalog/books");
      called = true;
      return new Response(JSON.stringify({ ok: true, books: [], page: 1, page_size: 24, total: 0, total_pages: 0 }));
    };
    const api = await catalogModule(true);
    assert.deepEqual(await api.getCatalogBooks(), { ok: true, books: [], page: 1, page_size: 24, total: 0, total_pages: 0 });
    assert.equal(called, true);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__catalogTestRpc;
  }
});

test("the default production build retains the original RPC and input normalization", async () => {
  const originalFetch = globalThis.fetch;
  try {
    let called = false;
    globalThis.fetch = () => { throw new Error("Unhosted Rust service must not run in the default build"); };
    globalThis.__catalogTestRpc = async (name, args) => {
      assert.equal(name, "catalog_books_page");
      assert.deepEqual(args, { p_page: 1, p_page_size: 60, p_search: "Circe", p_genres: ["Romance"], p_genre_mode: "any", p_year: "2026", p_book_id: "book-42" });
      called = true;
      return { data: { books: [], total: 0 }, error: null };
    };
    const api = await catalogModule(false);
    const result = await api.getCatalogBooks({ page: -4, pageSize: 100, search: " Circe ", genres: [" Romance ", "", null], genreMode: "unexpected", year: " 2026 ", bookId: " book-42 " });
    assert.deepEqual(result, { ok: true, books: [], page: 1, page_size: 60, total: 0, total_pages: 0 });
    assert.equal(called, true);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__catalogTestRpc;
  }
});
