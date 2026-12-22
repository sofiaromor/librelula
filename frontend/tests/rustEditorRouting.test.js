import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";

// Compila createBookApi.ts real; solo Supabase es un doble de prueba.
async function editorModule(enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: {
      "import.meta.env.VITE_RUST_EDITOR": JSON.stringify(enabled ? "true" : "false"),
      "import.meta.env.VITE_RUST_EXPLORE": JSON.stringify("false"),
    },
    plugins: [{
      name: "editor-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (source === "./supabase.js" ? "\0editor-test:supabase" : null),
      load: (id) => (id === "\0editor-test:supabase" ? `export const supabase = {
        auth: {
          getSession: async () => ({ data: { session: { access_token: "aaa.bbb.ccc" } } }),
          getUser: async () => globalThis.__editorTestUser(),
        },
        from: (table) => globalThis.__editorTestFrom(table),
      };` : null),
    }],
    build: {
      write: false, minify: false,
      lib: { entry: fileURLToPath(new URL("../src/lib/createBookApi.ts", import.meta.url)), formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const chunk = [result].flat().flatMap((output) => output.output).find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=editor-${enabled}.mjs`).toString("base64")}`);
}

const table = (columns, rows) => ({ columns, rows });
const identities = (books = [], editions = []) => ({
  ok: true,
  books: table(["id", "title", "author", "isbn"], books),
  editions: table(["id", "book_id", "title", "isbn", "is_primary", "binding"], editions),
});

async function withRust(answer, run) {
  const originalFetch = globalThis.fetch;
  const calls = [];
  try {
    globalThis.__editorTestFrom = () => { throw new Error("Supabase must not be queried in the Rust build"); };
    globalThis.__editorTestUser = () => { throw new Error("Supabase auth must not be used in the Rust build"); };
    globalThis.fetch = async (url, options) => {
      const call = { method: options.method, url, headers: options.headers, body: options.body && JSON.parse(options.body) };
      calls.push(call);
      const [status, body] = answer(call);
      return new Response(JSON.stringify(body), { status });
    };
    await run(await editorModule(true), calls);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__editorTestFrom;
    delete globalThis.__editorTestUser;
  }
}

const me = (isAdmin) => [200, { ok: true, profile: { id: "yo", legacy_id: 7, is_admin: isAdmin } }];
const summary = (calls) => calls.map((call) => `${call.method} ${call.url}`);
const input = { id: "b1", title: "Obra", author: "Autora", hero_color: "#000", themes: ["amor"] };

test("importing a new work uses the Rust routes and keeps the response", async () => {
  await withRust(({ url }) => {
    if (url === "/api/me") return me(true);
    if (url.startsWith("/api/editor/identities")) return [200, identities()];
    return [200, { ok: true, book: { id: "b1", title: "Obra" } }];
  }, async (api, calls) => {
    const result = await api.importExternalCatalogBook(input);
    assert.deepEqual(result, { ok: true, already_exists: false, result_type: "work_created", book: { id: "b1", title: "Obra" } });
    assert.deepEqual(summary(calls), [
      "GET /api/me", "GET /api/editor/identities", "GET /api/editor/identities?only=books", "POST /api/editor/books",
    ]);
    const { body } = calls.at(-1);
    assert.equal(body.book.id, "b1");
    assert.equal(body.edition.book_id, "b1");
    assert.equal(body.visual, null);
    assert.deepEqual(body.taxonomy, [{ book_id: "b1", kind: "theme", value: "amor", position: 0 }]);
    assert.ok(!("review_status" in body.book));
    assert.equal(calls[0].headers.Authorization, "Bearer aaa.bbb.ccc");
  });
});

test("a duplicate found after a failed edition is still reported as existing", async () => {
  let attempts = 0;
  await withRust(({ url, method }) => {
    if (url === "/api/me") return me(true);
    if (url === "/api/editor/identities") {
      const editions = [["e1", "b1", "Obra", "1111111111", true, null]];
      if (attempts) editions.push(["e2", "b1", "Obra", "2222222222", false, "Bolsillo"]);
      return [200, identities([["b1", "Obra", "Autora", null]], editions)];
    }
    if (url.startsWith("/api/editor/identities")) return [200, identities([["b1", "Obra", "Autora", null]])];
    if (method === "POST") { attempts += 1; return [500, { error: "No se pudieron consultar las ediciones." }]; }
    return [200, { ok: true, book: { id: "b1", title: "Obra", author: "Autora" } }];
  }, async (api) => {
    const result = await api.importExternalCatalogBook({ title: "Obra", author: "Autora", isbn: "2222222222", binding: "Bolsillo" });
    assert.equal(result.result_type, "existing_edition");
    assert.equal(result.already_exists, true);
    assert.equal(attempts, 1);
  });
});

test("creating, editing, deleting and reading editions keep their shapes", async () => {
  await withRust(({ url, method }) => {
    if (url === "/api/me") return me(true);
    if (method === "DELETE") return [200, { ok: true, deleted: true, id: "b1" }];
    if (url.endsWith("/editions")) return [200, { ok: true, editions: [] }];
    return [200, { ok: true, book: { id: "b1", title: "Obra" } }];
  }, async (api, calls) => {
    const book = { id: "b1", title: "Obra" };
    assert.deepEqual(await api.createCatalogBook(input), { ok: true, book });
    assert.deepEqual(await api.updateCatalogBook(input), { ok: true, book });
    assert.equal(calls.at(-1).method, "PUT");
    assert.ok(!("id" in calls.at(-1).body.patch));
    assert.equal(calls.at(-1).body.edition.edition_label, "Edición principal");
    assert.deepEqual(await api.deleteCatalogBook({ id: "b1" }), { ok: true, deleted: true, id: "b1" });
    assert.deepEqual(await api.getCatalogBookEditions("b1"), { ok: true, editions: [], visuals_warning: "" });
  });
});

test("messages and status codes match the original", async () => {
  await withRust(({ url }) => (url === "/api/me" ? [401, { error: "Inicia sesión para continuar." }] : [500, {}]), async (api) => {
    await assert.rejects(api.createCatalogBook(input), { message: "Inicia sesión para proponer libros.", status: 401 });
  });
  await withRust(({ url }) => (url === "/api/me" ? me(false) : [500, {}]), async (api, calls) => {
    await assert.rejects(api.deleteCatalogBook({ id: "b1" }), { message: "Solo una administradora puede eliminar libros.", status: 403 });
    assert.deepEqual(summary(calls), ["GET /api/me"]);
  });
  await withRust(({ url }) => {
    if (url === "/api/me") return me(true);
    if (url.startsWith("/api/editor/identities")) return [200, identities()];
    return [500, { error: "No se pudo crear el libro." }];
  }, async (api) => {
    await assert.rejects(api.importExternalCatalogBook(input), { message: "No se pudo importar el libro.", status: 500 });
  });
});

test("the default build keeps the original Supabase queries", async () => {
  const originalFetch = globalThis.fetch;
  try {
    globalThis.fetch = async () => { throw new Error("Rust must not be called in the default build"); };
    const tables = [];
    globalThis.__editorTestUser = async () => ({ data: { user: { id: "yo" } }, error: null });
    globalThis.__editorTestFrom = (name) => { tables.push(name); throw new Error("stop"); };
    const api = await editorModule(false);
    await assert.rejects(api.createCatalogBook(input), /stop/);
    await assert.rejects(api.getCatalogBookEditions("b1"), /stop/);
    assert.deepEqual(tables, ["profiles", "book_editions"]);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__editorTestFrom;
    delete globalThis.__editorTestUser;
  }
});
