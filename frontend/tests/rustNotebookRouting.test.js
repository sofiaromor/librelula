import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";

// Compila cada archivo real; solo Supabase es un doble de prueba.
async function load(name, enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_NOTEBOOK": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "notebook-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (source === "./supabase.js" ? "\0notebook-test:supabase" : null),
      load: (id) => (id === "\0notebook-test:supabase" ? `export const supabase = {
        auth: {
          getSession: async () => ({ data: { session: globalThis.__notebookToken
            ? { access_token: globalThis.__notebookToken } : null } }),
          getUser: async () => globalThis.__notebookUser(),
        },
        from: () => { throw new Error("supabase"); },
      };` : null),
    }],
    build: {
      write: false, minify: false,
      lib: { entry: fileURLToPath(new URL(`../src/lib/${name}.js`, import.meta.url)), formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const chunk = [result].flat().flatMap((output) => output.output).find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=${name}-${enabled}.mjs`).toString("base64")}`);
}

async function withDoubles(token, reply, run) {
  const originalFetch = globalThis.fetch;
  const calls = [];
  try {
    globalThis.__notebookToken = token;
    globalThis.__notebookUser = () => { throw new Error("supabase"); };
    globalThis.fetch = async (url, options) => {
      calls.push({ url, method: options.method, body: options.body && JSON.parse(options.body) });
      const [status, body] = reply(url);
      return new Response(JSON.stringify(body), { status });
    };
    await run(calls);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__notebookToken;
    delete globalThis.__notebookUser;
  }
}

const row = { id: 1, book_id: "b1", quote: null, page: null, color: "", created_at: null, extra: true };
const postit = { id: 1, book_id: "b1", quote: "", page: null, color: "yellow", created_at: null };

test("post-its go to Rust and keep their shape", async () => {
  const api = await load("bookPostitsApi", true);
  const reply = () => [200, { authenticated: true, postits: [row], postit: row, deleted: true }];
  await withDoubles("aaa.bbb.ccc", reply, async (calls) => {
    assert.deepEqual(await api.getBookPostits({ bookId: " b1 " }), { authenticated: true, postits: [postit] });
    assert.deepEqual(await api.createBookPostit({ book_id: "b1", quote: " x ", page: "3", color: "pink" }),
      { authenticated: true, postit });
    assert.deepEqual(await api.deleteBookPostit({ id: "9" }), { authenticated: true, deleted: true, id: 9 });
    assert.deepEqual(calls.map((c) => [c.method, c.url]), [
      ["GET", "/api/notebook/postits?book_id=b1"],
      ["POST", "/api/notebook/postits"],
      ["DELETE", "/api/notebook/postits/9"],
    ]);
    assert.deepEqual(calls[1].body, { book_id: "b1", quote: "x", page: "3", color: "pink" });
  });
  await withDoubles(null, reply, async (calls) => {
    assert.deepEqual(await api.getBookPostits({ bookId: "" }), { authenticated: false, postits: [] });
    await assert.rejects(api.createBookPostit({}), { message: "Inicia sesión para guardar post-its.", status: 401 });
    await assert.rejects(api.deleteBookPostit({ id: 1 }), { message: "Inicia sesión para eliminar post-its.", status: 401 });
    assert.equal(calls.length, 0);
  });
});

test("my reviews are normalized like the original", async () => {
  const api = await load("myReviewsApi", true);
  const rows = [
    { id: 2, book_id: "b1", score: "4", notes: " Bien ", finished_at: "2026-01-01" },
    { id: 1, book_id: "b1", score: null, notes: "Otra", started_at: "2026-02-01" },
    { id: 0, book_id: "sin-libro", score: 5 },
  ];
  await withDoubles("aaa.bbb.ccc", () => [200, { authenticated: true, rows, books: [{ id: "b1", title: "T" }] }], async () => {
    const { authenticated, reviews } = await api.getMyReviews();
    assert.equal(authenticated, true);
    assert.deepEqual(reviews.map((r) => [r.id, r.score, r.review, r.date, r.read_count]),
      [[1, null, "Otra", "2026-02-01", 0], [2, 4, "Bien", "2026-01-01", 0]]);
    assert.deepEqual(reviews[0].book, { id: "b1", title: "T", themes: [], aesthetics: [], audiences: [] });
  });
  await withDoubles(null, () => [500, {}], async (calls) => {
    assert.deepEqual(await api.getMyReviews(), { authenticated: false, reviews: [] });
    assert.equal(calls.length, 0);
  });
});

test("proposals and moderation return the rows and Rust messages", async () => {
  const mine = await load("myBookProposalsApi", true);
  const admin = await load("bookModerationApi", true);
  const reply = () => [200, { ok: true, items: [{ id: "b1" }], item: { id: "b1" } }];
  await withDoubles("aaa.bbb.ccc", reply, async (calls) => {
    assert.deepEqual(await mine.getMyBookProposals(), [{ id: "b1" }]);
    assert.deepEqual(await admin.getPendingBookProposals(), [{ id: "b1" }]);
    assert.deepEqual(await admin.approveBookProposal("b1"), { id: "b1" });
    assert.deepEqual(await admin.rejectBookProposal("b 1", " no "), { id: "b1" });
    assert.deepEqual(calls.map((c) => c.url), [
      "/api/notebook/proposals",
      "/api/notebook/moderation",
      "/api/notebook/moderation/b1/approve",
      "/api/notebook/moderation/b%201/reject",
    ]);
    assert.deepEqual(calls[3].body, { note: "no" });
  });
  const forbidden = () => [403, { error: "Solo una administradora puede revisar propuestas." }];
  await withDoubles("aaa.bbb.ccc", forbidden, async () => {
    await assert.rejects(admin.getPendingBookProposals(), { message: "Solo una administradora puede revisar propuestas." });
  });
  await withDoubles(null, reply, async (calls) => {
    assert.deepEqual(await mine.getMyBookProposals(), []);
    await assert.rejects(admin.approveBookProposal("b1"), { message: "Inicia sesión para revisar propuestas." });
    assert.equal(calls.length, 0);
  });
});

test("the default build never calls Rust", async () => {
  const postits = await load("bookPostitsApi", false);
  const reviews = await load("myReviewsApi", false);
  const mine = await load("myBookProposalsApi", false);
  const admin = await load("bookModerationApi", false);
  await withDoubles("aaa.bbb.ccc", () => [200, {}], async (calls) => {
    for (const run of [
      () => postits.getBookPostits({ bookId: "b1" }),
      () => reviews.getMyReviews(),
      () => mine.getMyBookProposals(),
      () => admin.getPendingBookProposals(),
    ]) {
      await assert.rejects(run(), /supabase/);
    }
    assert.equal(calls.length, 0);
  });
});
