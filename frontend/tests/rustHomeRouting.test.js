import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import { fetchRustHome } from "../src/lib/rustSessionApi.js";

// Compila el homeDashboardFastApi real; solo Supabase es un doble de prueba.
async function homeModule(enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_HOME": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "home-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (source === "./supabase.js" ? "\0home-test:supabase" : null),
      load: (id) => (id === "\0home-test:supabase" ? `export const supabase = {
        auth: { getSession: async () => ({ data: { session: { access_token: "aaa.bbb.ccc", user: { id: "yo" } } } }) },
        from: (table) => globalThis.__homeTestFrom(table),
      };` : null),
    }],
    build: {
      write: false, minify: false,
      lib: { entry: fileURLToPath(new URL("../src/lib/homeDashboardFastApi.js", import.meta.url)), formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const chunk = [result].flat().flatMap((output) => output.output).find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=home-${enabled}.mjs`).toString("base64")}`);
}

const home = (logs) => ({
  ok: true, context: { authId: "yo" }, weekly: { page_goal: 100, logs },
  friendsReading: [], feed: [{ key: "post:1" }], clubs: { total: 0, items: [], featured: null },
});

test("the opt-in build loads Inicio with a single Rust request", async () => {
  const originalFetch = globalThis.fetch;
  try {
    globalThis.__homeTestFrom = () => { throw new Error("Supabase must not be queried in the Rust build"); };
    const calls = [];
    globalThis.fetch = async (url, options) => {
      calls.push({ url: new URL(url, "https://librelula.test"), options });
      const day = calls[0].url.searchParams.get("week_end");
      const log = { book_id: "b", created_at: new Date(Date.parse(day) - 36 * 3_600_000).toISOString() };
      return new Response(JSON.stringify(home([{ ...log, pages_delta: 30 }, { ...log, pages_delta: 20 }])));
    };
    const api = await homeModule(true);
    const [data] = await Promise.all([api.getHomeDashboardData(), api.getHomeDashboardData()]);
    await api.getHomeDashboardData();
    assert.equal(calls.length, 1, "las peticiones simultáneas y repetidas se comparten");
    assert.equal(calls[0].url.pathname, "/api/me/home");
    assert.equal(calls[0].options.headers.Authorization, "Bearer aaa.bbb.ccc");
    const { weekly } = data;
    assert.deepEqual(
      [weekly.pageGoal, weekly.pagesRead, weekly.sessions, weekly.booksTouched, weekly.progress, weekly.days.length],
      [100, 50, 2, 1, 50, 7],
    );
    assert.deepEqual(data.feed, [{ key: "post:1" }]);
    api.invalidateHomeDataCaches();
    await api.getHomeDashboardData();
    assert.equal(calls.length, 2, "tras un cambio se vuelve a pedir");
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__homeTestFrom;
  }
});

test("the default build keeps the original Supabase queries", async () => {
  const originalFetch = globalThis.fetch;
  try {
    globalThis.fetch = async () => { throw new Error("Rust must not be called in the default build"); };
    const tables = [];
    globalThis.__homeTestFrom = (table) => { tables.push(table); throw new Error("stop"); };
    const api = await homeModule(false);
    await assert.rejects(api.getHomeDashboardData(), /stop/);
    assert.deepEqual(tables, ["profiles"]);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__homeTestFrom;
  }
});

test("an incomplete Rust answer is an error, never an empty Inicio", async () => {
  const options = { getToken: async () => "aaa.bbb.ccc" };
  for (const body of [{ ok: true }, { ...home([]), feed: null }]) {
    await assert.rejects(
      fetchRustHome("a", "b", { ...options, fetchImpl: async () => new Response(JSON.stringify(body)) }),
      (error) => error.status === 502,
    );
  }
});
