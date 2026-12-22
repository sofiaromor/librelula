import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";

// Compila el bookReviewsApi real con el interruptor encendido o apagado. Solo
// Supabase es un doble de prueba; la bifurcación y el adaptador son código real.
async function reviewsModule(enabled) {
  const entry = fileURLToPath(new URL("../src/lib/bookReviewsApi.js", import.meta.url));
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_REVIEWS": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "reviews-routing-test-services",
      enforce: "pre",
      resolveId(source) {
        return source === "./supabase.js" ? "\0reviews-test:supabase" : null;
      },
      load(id) {
        if (id !== "\0reviews-test:supabase") return null;
        return `export const supabase = {
          auth: {
            getSession: async () => ({ data: { session: { access_token: "aaa.bbb.ccc" } } }),
            getUser: async () => ({ data: { user: null }, error: null }),
          },
          from: (table) => globalThis.__reviewsTestFrom(table),
        };`;
      },
    }],
    build: {
      write: false, minify: false, lib: { entry, formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const outputs = (Array.isArray(result) ? result : [result]).flatMap((output) => output.output);
  const chunk = outputs.find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=librelula-reviews-routing-test-${enabled}.mjs`).toString("base64")}`);
}

test("the opt-in build reads reviews through Rust with the session token", async () => {
  const originalFetch = globalThis.fetch;
  try {
    globalThis.__reviewsTestFrom = () => { throw new Error("Supabase must not be queried in the Rust build"); };
    const calls = [];
    globalThis.fetch = async (url, options) => {
      calls.push({ url, options });
      return new Response(JSON.stringify({
        authenticated: true, summary: {}, reviews: [], insights: {}, options: {},
      }));
    };
    const api = await reviewsModule(true);
    const data = await api.getBookReviews({ bookId: "libro-1" });
    assert.equal(data.authenticated, true);
    assert.equal(calls[0].url, "/api/books/libro-1/reviews");
    assert.equal(calls[0].options.headers.Authorization, "Bearer aaa.bbb.ccc");
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__reviewsTestFrom;
  }
});

test("the default build keeps the original Supabase queries", async () => {
  const originalFetch = globalThis.fetch;
  try {
    globalThis.fetch = async () => { throw new Error("Rust must not be called in the default build"); };
    const tables = [];
    globalThis.__reviewsTestFrom = (table) => {
      tables.push(table);
      const query = {
        select: () => query, eq: () => query, in: () => query,
        maybeSingle: async () => ({ data: table === "books" ? { id: "libro-1" } : null, error: null }),
        then: (resolve) => resolve({ data: [], error: null }),
      };
      return query;
    };
    const api = await reviewsModule(false);
    const data = await api.getBookReviews({ bookId: "libro-1" });
    assert.equal(data.authenticated, false);
    assert.deepEqual(tables.slice(0, 4), ["books", "user_books", "review_vibes", "review_atmosphere"]);
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__reviewsTestFrom;
  }
});
