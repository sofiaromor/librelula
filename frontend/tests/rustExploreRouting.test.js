import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";

// Compila los módulos reales; solo Supabase y profileApi son dobles de prueba.
async function loadModule(name, enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_EXPLORE": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "explore-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (["./supabase.js", "./profileApi.js"].includes(source) ? `\0explore-test:${source}` : null),
      load(id) {
        if (id === "\0explore-test:./supabase.js") return `export const supabase = {
          auth: {
            getSession: async () => ({ data: { session: globalThis.__exploreTestSession } }),
            getUser: async () => ({ data: { user: null } }),
          },
          from: (table) => globalThis.__exploreTestFrom(table),
        };`;
        if (id === "\0explore-test:./profileApi.js") return "export const invalidateHomeReadingSnapshot = () => {};";
        return null;
      },
    }],
    build: {
      write: false, minify: false,
      lib: { entry: fileURLToPath(new URL(`../src/lib/${name}.js`, import.meta.url)), formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const chunk = [result].flat().flatMap((output) => output.output).find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=explore-${name}-${enabled}.mjs`).toString("base64")}`);
}

async function withDoubles({ session = null, fetch, from = () => { throw new Error("Supabase no debe consultarse"); } }, run) {
  const originalFetch = globalThis.fetch;
  globalThis.__exploreTestSession = session;
  globalThis.__exploreTestFrom = from;
  globalThis.fetch = fetch;
  try {
    await run();
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__exploreTestSession;
    delete globalThis.__exploreTestFrom;
  }
}

const reply = (body, status = 200) => new Response(JSON.stringify(body), { status });
const session = { access_token: "aaa.bbb.ccc" };

test("con el interruptor, el catálogo pasa por Rust y conserva la forma", async () => {
  const calls = [];
  const fetch = async (path, options) => {
    const url = new URL(path, "https://librelula.test");
    calls.push({ url, options });
    switch (url.pathname) {
      case "/api/explore/sagas": return reply({ ok: true, books: [{ id: 1 }] });
      case "/api/explore/discovery": return reply({
        ok: true, latest: [], weekly: [], upcoming: [], recommendations: [],
        recommendations_authenticated: false, recommendations_ready: false,
      });
      case "/api/explore/release-alerts": return reply({ ok: true, authenticated: false, edition_ids: [] });
      case "/api/explore/user-books": return reply({ ok: true, authenticated: true, rows: [{ book_id: 4, status: "reading" }] });
      default: return reply({ ok: true, active: true, edition_id: "e" });
    }
  };
  await withDoubles({ fetch }, async () => {
    const api = await loadModule("catalogApi", true);
    assert.deepEqual(await api.getCatalogSagaBooks(), []);
    assert.equal(calls.length, 0, "sin saga no se pide nada");
    assert.deepEqual(await api.getCatalogSagaBooks({ sagaName: "Mistborn" }), [{ id: 1 }]);
    assert.ok(calls[0].url.searchParams.getAll("name").includes("Nacidos de la bruma"));
    assert.ok(calls[0].url.searchParams.getAll("key").includes("nacidos-de-la-bruma"));
    assert.equal(calls[0].options.headers.Authorization, undefined);
    assert.equal((await api.getCatalogDiscovery()).recommendations_ready, false);
    assert.match(calls[1].url.searchParams.get("today"), /^\d{4}-\d{2}-\d{2}$/);
    assert.deepEqual(await api.getCatalogReleaseAlerts(), { authenticated: false, edition_ids: [] });
    await assert.rejects(api.setCatalogReleaseAlert({ editionId: "e", active: true }),
      (error) => error.status === 401 && /Esperados/.test(error.message));
    globalThis.__exploreTestSession = session;
    await assert.rejects(api.setCatalogReleaseAlert({ editionId: " ", active: true }), /Falta la edición/);
    assert.deepEqual(await api.setCatalogReleaseAlert({ editionId: "e", active: 1 }), { ok: true, active: true, edition_id: "e" });
    assert.equal(calls.at(-1).options.method, "PUT");
    assert.equal(calls.at(-1).options.headers.Authorization, "Bearer aaa.bbb.ccc");
    const one = await api.getCatalogUserBooks({ bookId: 4 });
    assert.deepEqual([one.item.status, one.item.progress, one.item.progress_mode], ["reading", 0, "percentage"]);
    assert.deepEqual(Object.keys((await api.getCatalogUserBooks()).items), ["4"]);
  });
});

test("autores y texturas usan Rust, con lotes y sin perder libros si fallan", async () => {
  const bodies = [];
  let status = "ok";
  const fetch = async (path, options) => {
    if (path.startsWith("/api/explore/authors")) return reply({ ok: true, author: "Ana", books: [], upcoming: [] });
    const body = JSON.parse(options.body);
    bodies.push(body);
    if (status === "down") return reply({ error: "no" }, 502);
    const editions = body.book_ids ? [{ id: `e${body.book_ids[0]}`, book_id: Number(body.book_ids[0]), is_primary: true }] : [];
    return reply({ ok: true, editions, visuals: [], visuals_status: status });
  };
  await withDoubles({ fetch }, async () => {
    const authors = await loadModule("authorsApi", true);
    assert.deepEqual(await authors.getAuthorProfile(" Ana "), { author: "Ana", books: [], upcoming: [] });
    await assert.rejects(authors.getAuthorProfile(""), /ningún autor/);

    const visuals = await loadModule("bookVisualsApi", true);
    const items = Array.from({ length: 150 }, (_, i) => ({ book_id: i + 1, book: {} }));
    const attached = await visuals.attachLibraryVisuals(items);
    assert.deepEqual(bodies.map((body) => body.book_ids.length), [100, 50]);
    assert.equal(attached.items[0].visual_edition.id, "e1");
    assert.equal(attached.items[0].editions[0].visual, null);
    assert.equal(attached.warning, "");
    status = "error";
    const partial = await visuals.attachEditionVisuals([{ id: "a" }]);
    assert.deepEqual(partial.editions, [{ id: "a" }]);
    assert.match(partial.warning, /texturas/);
    status = "down";
    const failed = await visuals.attachLibraryVisuals(items);
    assert.equal(failed.items, items);
    assert.match(failed.warning, /No se pudieron cargar las ediciones/);
  });
});

test("un error de Rust conserva su mensaje y nunca se vuelve lista vacía", async () => {
  await withDoubles({ fetch: async () => reply({ error: "No se pudieron cargar los libros de esta saga." }, 500) }, async () => {
    const api = await loadModule("catalogApi", true);
    await assert.rejects(api.getCatalogSagaBooks({ sagaKey: "x" }), /esta saga/);
    await assert.rejects(api.getCatalogDiscovery(), (error) => error.status === 500);
  });
});

test("sin el interruptor se conservan las consultas originales a Supabase", async () => {
  const tables = [];
  const doubles = {
    fetch: async () => { throw new Error("Rust no debe llamarse"); },
    from: (table) => { tables.push(table); throw new Error("stop"); },
  };
  await withDoubles(doubles, async () => {
    const catalog = await loadModule("catalogApi", false);
    await assert.rejects(catalog.getCatalogSagaBooks({ sagaKey: "x" }), /stop/);
    await assert.rejects(catalog.getCatalogDiscovery(), /stop/);
    const authors = await loadModule("authorsApi", false);
    await assert.rejects(authors.getAuthorProfile("Ana"), /stop/);
    const visuals = await loadModule("bookVisualsApi", false);
    await assert.rejects(visuals.attachEditionVisuals([{ id: "a" }]), /stop/);
    await assert.rejects(visuals.attachLibraryVisuals([{ book_id: 1 }]), /stop/);
    assert.deepEqual(tables, ["books", "books", "books", "book_edition_visuals", "book_editions"]);
  });
});
