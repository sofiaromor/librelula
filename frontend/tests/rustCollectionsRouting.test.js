import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";

// Compila los módulos reales; solo Supabase es un doble de prueba.
async function load(file, enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_COLLECTIONS": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "collections-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (source === "./supabase.js" ? "\0collections-test:supabase" : null),
      load: (id) => (id === "\0collections-test:supabase" ? `export const supabase = {
        auth: {
          getSession: async () => ({ data: { session: globalThis.__session } }),
          getUser: async () => ({ data: { user: globalThis.__session?.user || null } }),
        },
        from: (table) => globalThis.__from(table),
      };` : null),
    }],
    build: {
      write: false, minify: false,
      lib: { entry: fileURLToPath(new URL(`../src/lib/${file}`, import.meta.url)), formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const chunk = [result].flat().flatMap((output) => output.output).find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=${file}-${enabled}.mjs`).toString("base64")}`);
}

const session = { access_token: "aaa.bbb.ccc", user: { id: "yo" } };

async function withDoubles(answer, run) {
  const originalFetch = globalThis.fetch;
  const calls = [];
  const tables = [];
  globalThis.__session = session;
  globalThis.__from = (table) => { tables.push(table); throw new Error("stop"); };
  globalThis.fetch = async (url, options) => {
    calls.push([options.method, url, options.body ? JSON.parse(options.body) : undefined]);
    return new Response(JSON.stringify(answer(url, options)));
  };
  try {
    await run(calls, tables);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__from;
    delete globalThis.__session;
  }
}

test("the opt-in build sends every collection action to Rust", async () => {
  const answer = () => ({ ok: true, collections: [{ id: "c" }], collection: { id: "c" }, id: "c", viewerId: "yo", available: true });
  await withDoubles(answer, async (calls, tables) => {
    const reader = await load("collectionsApi.js", true);
    const library = await load("libraryCollections.js", true);
    assert.deepEqual(await reader.getPublicCollections({ creatorId: "u", limit: 99 }), [{ id: "c" }]);
    assert.deepEqual(await reader.toggleCollectionLike("c", false), { liked: false });
    assert.deepEqual(await reader.createReaderCollection({ title: "Uno", bookIds: [1] }), { id: "c" });
    assert.deepEqual(await library.getProfileCollections(""), { available: true, viewerId: "yo", collections: [{ id: "c" }] });
    assert.equal(await library.saveLibraryCollection({ name: " N ", accentColor: "#c97d60" }), "c");
    assert.equal(await library.saveLibraryCollection({ id: "c", name: "N" }), "c");
    await library.deleteLibraryCollection("c");
    await library.setCollectionFollow("c", true);
    await library.deleteLibraryCollection("");
    assert.deepEqual(calls.map(([method, url]) => `${method} ${url}`), [
      "GET /api/collections/public?limit=30&creator_id=u",
      "DELETE /api/collections/c/like",
      "POST /api/collections/reader",
      "GET /api/collections/library/profile/yo",
      "POST /api/collections/library",
      "PUT /api/collections/library/c",
      "DELETE /api/collections/library/c",
      "PUT /api/collections/library/c/follow",
    ]);
    assert.deepEqual(calls[4][2], { name: "N", description: "", accent_color: "#c97d60", book_ids: [] });
    assert.deepEqual(tables, []);
  });
});

test("a missing schema is still detected as before", async () => {
  await withDoubles(() => ({ ok: true, unavailable: true, collections: [], viewerId: "yo" }), async () => {
    const library = await load("libraryCollections.js", true);
    assert.deepEqual(await library.getProfileCollections("p"), { available: false, unavailable: true, collections: [], viewerId: "yo" });
    for (const action of [
      () => library.saveLibraryCollection({ name: "N" }),
      () => library.deleteLibraryCollection("c"),
      () => library.setCollectionFollow("c", false),
    ]) {
      await assert.rejects(action(), (error) => error instanceof library.CollectionUnavailableError
        && library.isCollectionUnavailableError(error)
        && error.message === "Las colecciones todavía no están activadas en Librélula.");
    }
  });
});

test("without session the opt-in build keeps the original messages", async () => {
  await withDoubles(() => ({ ok: true, collections: [] }), async (calls) => {
    const reader = await load("collectionsApi.js", true);
    const library = await load("libraryCollections.js", true);
    globalThis.__session = null;
    await assert.rejects(reader.toggleCollectionLike("c", true), /Inicia sesión para continuar\./);
    await assert.rejects(library.saveLibraryCollection({ name: "N" }), /Inicia sesión para guardar una colección\./);
    await assert.rejects(library.setCollectionFollow("c", true), /Inicia sesión para seguir colecciones\./);
    assert.deepEqual(await library.getProfileCollections(""), { available: true, collections: [], viewerId: "" });
    assert.equal(calls.length, 0);
  });
});

test("the default build keeps the original Supabase queries", async () => {
  await withDoubles(() => ({ ok: true }), async (calls, tables) => {
    const reader = await load("collectionsApi.js", false);
    const library = await load("libraryCollections.js", false);
    await assert.rejects(reader.getPublicCollections(), /stop/);
    await assert.rejects(library.getProfileCollections("p"), /stop/);
    assert.deepEqual(tables, ["reader_collections", "library_collections"]);
    assert.equal(calls.length, 0);
  });
});
