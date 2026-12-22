import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const ID = "33333333-3333-4333-8333-333333333333";
const STUBS = {
  "./supabase.js": "export const supabase = globalThis.__readerSupabase;",
  "./homeDashboardApi.js": "export const publishReaderPost = (...args) => globalThis.__readerPublish(...args);",
  "./catalogApi.js": "export const saveCatalogUserBookProgress = async () => ({ item: { id: 'libro' } });",
  "./bookVisualsApi.js": "export const attachLibraryVisuals = async (items) => ({ items, warning: '' });",
};

// Compila los módulos reales; Supabase y lo ajeno al lector son dobles.
async function load(file, enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: {
      "import.meta.env.VITE_RUST_READER": JSON.stringify(enabled ? "true" : "false"),
      "import.meta.env.VITE_RUST_LIBRARY": JSON.stringify("false"),
    },
    plugins: [{
      name: "reader-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (STUBS[source] ? `\0reader-test:${source}` : null),
      load: (id) => (id.startsWith("\0reader-test:") ? STUBS[id.slice(13)] : null),
    }],
    build: {
      write: false, minify: false,
      lib: { entry: fileURLToPath(new URL(`../src/lib/${file}.js`, import.meta.url)), formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const chunk = [result].flat().flatMap((output) => output.output).find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=${file}-${enabled}.mjs`).toString("base64")}`);
}

const files = [];
const tables = [];
const session = { access_token: "aaa.bbb.ccc", user: { id: "yo" } };
globalThis.__readerSupabase = {
  auth: {
    getUser: async () => ({ data: { user: session.user }, error: null }),
    getSession: async () => ({ data: { session } }),
  },
  from: (table) => { tables.push(table); throw new Error("stop"); },
  rpc: (name) => { tables.push(name); throw new Error("stop"); },
  storage: {
    from: (bucket) => ({
      upload: async (path) => { files.push(["upload", bucket, path]); return { error: null }; },
      remove: async (paths) => { files.push(["remove", bucket, ...paths]); return { error: null }; },
      createSignedUrl: async (path) => ({ data: { signedUrl: `signed:${path}` }, error: null }),
    }),
  },
};

const calls = [];
function serve(answers) {
  calls.length = 0;
  files.length = 0;
  tables.length = 0;
  globalThis.fetch = async (url, options) => {
    const { pathname, search } = new URL(url, "https://librelula.test");
    const key = `${options.method} ${pathname.replace("/api/me/reader/", "")}`;
    calls.push({ key, search, headers: options.headers, body: options.body && JSON.parse(options.body) });
    const [status, body] = answers[key] || [502, { error: `sin respuesta ${key}` }];
    return new Response(JSON.stringify(body), { status });
  };
}
const ok = (body = {}) => [200, { ok: true, ...body }];
const keys = () => calls.map((call) => call.key);
const annotation = { id: ID, book_id: "b", quote: "frase", locator: { page: 2 } };
const file = { name: "a.pdf", type: "application/pdf", size: 10 };
const image = { name: "a.PNG", type: "image/png", size: 10 };

test("con el interruptor apagado no se llama a Rust", async () => {
  serve({});
  globalThis.fetch = async () => { throw new Error("Rust must not be called"); };
  const home = await load("homeDashboardApiImpl", false);
  const reader = await load("readerApi", false);
  const library = await load("library", false);
  const clubs = await load("clubsApi", false);
  for (const run of [
    () => home.saveWeeklyPageGoal(10),
    () => home.recordReadingProgress({ bookId: "b", previousProgress: 1, newProgress: 2 }),
    () => home.searchReaderPostBooks("ab"),
    () => home.publishReaderPost({ body: "hola" }),
    () => home.getBookProgressThread("b"),
    () => home.toggleActivityLike("review:1"),
    () => home.addActivityComment("review:1", "x"),
    () => reader.getReaderBookAssets("b"),
    () => reader.getReaderDocuments("b"),
    () => reader.uploadReaderDocument({ bookId: "b", file }),
    () => reader.getReaderBookState("b"),
    () => reader.saveReaderBookProgress({ bookId: "b", progress: 1 }),
    () => reader.createReaderAnnotation({ bookId: "b", quote: "q" }),
    () => reader.deleteReaderAnnotation(ID),
    () => library.updatePersonalSpineCrop({ bookId: "b" }),
    () => library.removePersonalSpine({ bookId: "b" }),
    () => clubs.searchClubBooks("x"),
  ]) {
    await assert.rejects(run(), /stop/);
  }
});

test("Inicio usa Rust y conserva las formas", async () => {
  const home = await load("homeDashboardApiImpl", true);
  serve({
    "PUT weekly-goal": ok({ page_goal: 10000 }),
    "POST progress-log": ok({ entry: { id: 4 } }),
    "GET post-books": ok({ books: [{ id: "b", cover: "./c.jpg" }] }),
    "GET thread": ok({ rows: [{ entry_id: "e", progress: 40.4, previous_progress: null }] }),
    "POST likes": ok({ liked: true }),
    "POST comments": ok({ item: { id: ID } }),
  });
  assert.equal(await home.saveWeeklyPageGoal(99999), 10000);
  assert.deepEqual(await home.recordReadingProgress({ bookId: "b", previousProgress: 1, newProgress: 2, totalPages: 100 }), { id: 4 });
  assert.equal(await home.recordReadingProgress({ bookId: "b", previousProgress: 5, newProgress: 5 }), null);
  assert.deepEqual(await home.searchReaderPostBooks("ab"), [{ id: "b", cover: "/c.jpg" }]);
  assert.deepEqual(await home.getBookProgressThread("b"), [{
    id: "e", source: "progress", body: "", previous_progress: null, new_progress: 40,
    pages_delta: 0, spoiler: false, created_at: undefined,
  }]);
  assert.equal(await home.toggleActivityLike("review:1"), true);
  assert.deepEqual(await home.addActivityComment("review:1", ` ${"a".repeat(499)}🐸 `), { id: ID });
  assert.equal(calls[0].body.page_goal, 10000);
  assert.equal(calls[0].headers.Authorization, "Bearer aaa.bbb.ccc");
  assert.equal(calls.at(-1).body.body, "a".repeat(499), "no se envía medio emoji");
  assert.equal(calls.length, 6);
  assert.deepEqual(tables, []);
});

test("una publicación que falla borra la imagen ya subida", async () => {
  const home = await load("homeDashboardApiImpl", true);
  serve({ "POST posts": ok({ item: { id: ID } }) });
  assert.deepEqual(await home.publishReaderPost({ body: "hola", imageFile: image, bookId: "b" }), { id: ID });
  assert.equal(calls[0].body.image_path, files[0][2]);
  assert.match(files[0][2], /^yo\/[0-9a-f-]{36}\.png$/);
  serve({ "POST posts": [502, { error: "No se pudo publicar tu actividad." }] });
  await assert.rejects(home.publishReaderPost({ body: "hola", imageFile: image }), /No se pudo publicar/);
  assert.deepEqual(files.map((entry) => entry[0]), ["upload", "remove"]);
  assert.equal(files[0][2], files[1][2]);
});

test("el lector usa Rust; Storage sigue en el navegador", async () => {
  const reader = await load("readerApi", true);
  const row = { id: ID, book_id: "b", format: "pdf", storage_path: "yo/b/viejo.pdf", size_bytes: 3 };
  serve({
    "GET assets": ok({ book: { id: "b", pdf_file: "x", epub_file: "" } }),
    "GET documents": ok({ rows: [row] }),
    "POST documents": ok({ item: { ...row, storage_path: "yo/b/nuevo.pdf" } }),
    "GET state": ok({ progress: { progress: 120, locator: null }, annotations: [annotation] }),
    "PUT progress": ok({ item: { progress: 40, locator: { page: 2 } } }),
    [`DELETE documents/${ID}`]: ok(),
    [`DELETE annotations/${ID}`]: ok(),
  });
  assert.equal((await reader.getReaderBookAssets("b")).pdf_file, "x");
  assert.equal((await reader.getReaderDocuments("b"))[0].signed_url, "signed:yo/b/viejo.pdf");
  const uploaded = await reader.uploadReaderDocument({ bookId: "b", file });
  assert.equal(uploaded.signed_url.startsWith("signed:yo/b/"), true);
  assert.deepEqual(files.map((entry) => entry[0]), ["upload", "remove"]);
  assert.equal(files[1][2], "yo/b/viejo.pdf");
  assert.equal(calls.at(-1).body.storage_path, files[0][2]);
  const state = await reader.getReaderBookState("b");
  assert.equal(state.progress.progress, 100);
  assert.equal(state.annotations[0].kind, "postit");
  calls.length = 0;
  const saved = await reader.saveReaderBookProgress({ bookId: "b", progress: 40.2, currentPage: 2 });
  assert.deepEqual(saved, { progress: { progress: 40, locator: { page: 2 } }, libraryItem: { id: "libro" } });
  assert.deepEqual(keys(), ["PUT progress"], "una sola petición por guardado");
  await reader.deleteReaderDocument(row);
  await reader.deleteReaderAnnotation(ID);
  await assert.rejects(reader.deleteReaderAnnotation("../spines"), (error) => error.status === 400);
  assert.equal(calls.length, 3);
  assert.deepEqual(tables, []);
});

test("compartir una anotación la enlaza, y un documento que no se guarda se borra", async () => {
  const reader = await load("readerApi", true);
  globalThis.__readerPublish = async () => ({ id: "post" });
  serve({
    "POST annotations": ok({ item: annotation }),
    [`PUT annotations/${ID}/share`]: ok({ item: { ...annotation, shared_post_id: "post" } }),
  });
  const result = await reader.createReaderAnnotation({ bookId: "b", quote: "frase", share: true });
  assert.equal(result.annotation.shared_post_id, "post");
  assert.equal(result.shareError, "");
  assert.equal(calls[1].body.shared_post_id, "post");

  serve({ "GET documents": ok({ rows: [] }), "POST documents": [503, { error: "El lector todavía no está activado." }] });
  await assert.rejects(reader.uploadReaderDocument({ bookId: "b", file }), /todavía no está activado/);
  assert.deepEqual(files.map((entry) => entry[0]), ["upload", "remove"]);
  delete globalThis.__readerPublish;
});

test("lomos y buscador de clubes por Rust", async () => {
  const library = await load("library", true);
  const clubs = await load("clubsApi", true);
  serve({
    "GET spines": ok({ rows: [{ book_id: "b", storage_path: "yo/b/spine-1.jpg", crop_x: 20 }] }),
    "PATCH spines": ok(),
    "PUT spines": ok(),
    "DELETE spines": ok(),
    "GET club-books": ok({ books: [{ id: "b" }] }),
  });
  assert.deepEqual(await library.updatePersonalSpineCrop({ bookId: "b", crop: { x: 900 } }), {
    crop: { x: 100, y: 50, zoom: 1 }, showText: false,
  });
  const spine = await library.uploadPersonalSpine({ bookId: "b", file: { type: "image/jpeg", size: 9 } });
  assert.match(spine.path, /^yo\/b\/spine-\d+\.jpg$/);
  assert.deepEqual(files.map((entry) => entry[0]), ["upload", "remove"]);
  files.length = 0;
  await library.removePersonalSpine({ bookId: "b" });
  assert.deepEqual(files, [["remove", "library-spines", "yo/b/spine-1.jpg"]]);
  assert.deepEqual(await clubs.searchClubBooks("x"), [{ id: "b" }]);
  assert.deepEqual(keys(), ["PATCH spines", "GET spines", "PUT spines", "GET spines", "DELETE spines", "GET club-books"]);
  assert.deepEqual(tables, []);
});

test("Mi biblioteca mantiene los lomos por defecto si Rust falla", async () => {
  const library = await load("library", true);
  const rows = [{ id: 1, book_id: "b" }];
  const chain = { select: () => chain, eq: () => chain, single: async () => ({ data: { legacy_id: 7 } }), order: async () => ({ data: rows }) };
  const original = globalThis.__readerSupabase.from;
  globalThis.__readerSupabase.from = () => chain;
  try {
    serve({ "GET spines": ok({ rows: [{ book_id: "b", storage_path: "yo/b/spine-1.jpg" }, { book_id: "z" }] }) });
    assert.equal((await library.getMyLibrary()).items[0].personal_spine_url, "signed:yo/b/spine-1.jpg");
    serve({});
    const [item] = (await library.getMyLibrary()).items;
    assert.deepEqual([item.personal_spine_path, item.personal_spine_crop], ["", { x: 50, y: 50, zoom: 1 }]);
  } finally {
    globalThis.__readerSupabase.from = original;
  }
});
