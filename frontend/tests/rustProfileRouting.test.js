import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import { fetchRustProfileOverview, saveRustFavoriteBooks, saveRustProfileBio } from "../src/lib/rustProfileApi.js";

const ME = "11111111-1111-4111-8111-111111111111";
const OTHER = "22222222-2222-4222-8222-222222222222";
const USER = { id: ME, email: "yo@example.test" };

// Compila el profileApiImpl real; solo Supabase es un doble de prueba.
async function profileModule(enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_PROFILE": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "profile-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (source === "./supabase.js" ? "\0profile-test:supabase" : null),
      load: (id) => (id === "\0profile-test:supabase" ? `export const supabase = {
        auth: {
          getSession: async () => ({ data: { session: { access_token: "aaa.bbb.ccc", user: ${JSON.stringify(USER)} } } }),
          getUser: async () => ({ data: { user: ${JSON.stringify(USER)} } }),
        },
        from: (table) => globalThis.__profileTestFrom(table),
      };` : null),
    }],
    build: {
      write: false, minify: false,
      lib: { entry: fileURLToPath(new URL("../src/lib/profileApiImpl.js", import.meta.url)), formats: ["es"] },
      rollupOptions: { output: { inlineDynamicImports: true } },
    },
  });
  const chunk = [result].flat().flatMap((output) => output.output).find((item) => item.type === "chunk" && item.isEntry);
  return import(`data:text/javascript;base64,${Buffer.from(`${chunk.code}\n//# sourceURL=profile-${enabled}.mjs`).toString("base64")}`);
}

const person = (id, legacy_id, username) => ({
  id, legacy_id, username, display_name: null, avatar: null, bio: null, featured_collection_id: "c1",
});
const shelf = { id: 1, legacy_user_id: 5, book_id: "b1", status: "completed", score: 5, notes: "Bien", finished_at: "2026-12-01", added_at: "2026-11-01" };
const books = ["b1", "b2", "b3", "b4"].map((id) => ({ id, title: id, genre: "Fantasía", pages: 100 }));
const tables = {
  profiles: [person(ME, 5, "yo"), person(OTHER, 9, "otra")],
  user_books: [shelf, { legacy_user_id: 9, book_id: "b4", progress: 40, status: "reading" }],
  reading_progress_log: [{ legacy_user_id: 5, created_at: "2026-12-02" }],
  profile_favorite_books: [{ legacy_user_id: 5, book_id: "b2", sort_order: 0 }],
  profile_favorite_authors: [{ legacy_user_id: 5, author_name: " Ana ", sort_order: 0 }],
  reading_club_member_achievements: [{ id: 1, user_id: ME, club_id: 8 }],
  reading_clubs: [{ id: 8, name: "Club" }],
  reader_collections: [{ id: "c1", creator_id: ME, is_public: true, is_curated: false, title: "Mía" }],
  reader_collection_books: [{ collection_id: "c1", book_id: "b3" }],
  user_follows: [{ follower_id: ME, following_id: OTHER }],
  books,
};

function query(table) {
  const filters = [];
  let single = false;
  let head = false;
  const builder = {
    select: (_fields, options) => { head = Boolean(options?.head); return builder; },
    eq: (column, value) => { filters.push((row) => row[column] === value); return builder; },
    in: (column, values) => { filters.push((row) => values.includes(row[column])); return builder; },
    order: () => builder,
    limit: () => builder,
    single: () => { single = true; return builder; },
    then: (resolve) => {
      const data = tables[table].filter((row) => filters.every((keep) => keep(row)));
      return resolve(head ? { count: data.length } : { data: single ? data[0] : data, error: null });
    },
  };
  return builder;
}

// Las mismas filas, tal y como las reúne Rust para el perfil propio.
const own = {
  ok: true,
  viewer_id: ME,
  profile: tables.profiles[0],
  social: { followers: 0, following: 1 },
  circle: { follows: tables.user_follows, profiles: [tables.profiles[1]], readingRows: [tables.user_books[1]] },
  achievements: { rows: tables.reading_club_member_achievements, clubs: tables.reading_clubs },
  collections: { rows: tables.reader_collections, bookRows: tables.reader_collection_books },
  userBooks: [shelf],
  progressLogs: tables.reading_progress_log,
  favoriteRows: tables.profile_favorite_books,
  authorRows: tables.profile_favorite_authors,
  books,
};

async function withGlobals(run) {
  const originalFetch = globalThis.fetch;
  try {
    await run();
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__profileTestFrom;
  }
}

test("the Rust build returns the same overview with one cached request", () => withGlobals(async () => {
  globalThis.__profileTestFrom = query;
  globalThis.fetch = async () => { throw new Error("Rust must not be called in the default build"); };
  const original = await (await profileModule(false)).getProfileOverview();

  globalThis.__profileTestFrom = () => { throw new Error("Supabase must not be queried in the Rust build"); };
  const calls = [];
  globalThis.fetch = async (url, options) => {
    calls.push({ url, options });
    return new Response(JSON.stringify(own));
  };
  const api = await profileModule(true);
  const [data] = await Promise.all([api.getProfileOverview(), api.getProfileOverview(ME)]);
  await api.getProfileOverview();
  assert.equal(calls.length, 1, "las peticiones simultáneas y repetidas se comparten");
  assert.equal(calls[0].url, "/api/me/profile/overview");
  assert.equal(calls[0].options.headers.Authorization, "Bearer aaa.bbb.ccc");
  assert.deepEqual(data, original);
  assert.equal(data.favoriteBooks[0].id, "b2");
  assert.equal(data.featuredBooks[0].id, "b3");
  assert.equal(data.readerCircle[0].current_book.progress, 40);
  assert.equal(data.profile.email, USER.email);

  await assert.rejects(api.getProfileOverview("../me"), (error) => error.status === 404);
  assert.equal(calls.length, 1);
}));

test("the Rust build writes through Rust and invalidates the cache", () => withGlobals(async () => {
  globalThis.__profileTestFrom = () => { throw new Error("Supabase must not be queried in the Rust build"); };
  const calls = [];
  let value;
  globalThis.fetch = async (url, options) => {
    calls.push({ url, method: options.method, body: options.body && JSON.parse(options.body) });
    return new Response(JSON.stringify(options.method === "PUT" ? { ok: true, profile_id: ME, value } : own));
  };
  const api = await profileModule(true);
  api.invalidateProfileOverview(); // el módulo compilado se comparte entre pruebas
  await api.getProfileOverview();

  value = "images/avatar/avatar2.png";
  assert.equal(await api.updateProfileAvatar(value), value);
  await api.getProfileOverview();
  assert.equal(calls.filter((call) => call.method === "GET").length, 2);

  value = "hola";
  assert.equal(await api.updateProfileBio("  hola  "), "hola");
  assert.deepEqual(calls.at(-1), { url: "/api/me/profile/bio", method: "PUT", body: { bio: "hola" } });
  value = { avatarScale: 160 };
  await api.updateProfileVisualSettings({ avatarScale: 999 });
  assert.equal(calls.at(-1).body.settings.avatarScale, 160);
  value = "";
  assert.equal(await api.updateFeaturedCollection(null), "");
  value = ["b1"];
  assert.equal(await api.updateFavoriteBooks(["b1", "b1", ""]), undefined);
  assert.deepEqual(calls.at(-1).body, { book_ids: ["b1"] });
  assert.equal(await api.updateFavoriteAuthors([" Ana "]), undefined);
  assert.deepEqual(calls.at(-1).body, { author_names: ["Ana"] });
  assert.deepEqual(await api.updateFeaturedBooks(["b1"]), ["b1"]);
  await assert.rejects(api.updateProfileAvatar("otra.png"), /Ese icono no está disponible/);
}));

test("the default build keeps the original Supabase writes", () => withGlobals(async () => {
  globalThis.fetch = async () => { throw new Error("Rust must not be called in the default build"); };
  const touched = [];
  globalThis.__profileTestFrom = (table) => { touched.push(table); throw new Error("stop"); };
  const api = await profileModule(false);
  await assert.rejects(api.updateProfileBio("hola"), /stop/);
  await assert.rejects(api.updateFavoriteBooks(["b1"]), /stop/);
  assert.deepEqual(touched, ["profiles", "profiles"]);
}));

test("Rust errors keep the message and an incomplete overview is an error", async () => {
  const answer = (status, body) => ({ getToken: async () => "aaa.bbb.ccc", fetchImpl: async () => new Response(JSON.stringify(body), { status }) });
  await assert.rejects(fetchRustProfileOverview("", answer(200, { ...own, books: null })), (error) => error.status === 502);
  await assert.rejects(saveRustProfileBio("x", answer(401, { error: "Inicia sesión para continuar." })),
    { message: "Inicia sesión para editar tu descripción.", status: 401 });
  await assert.rejects(saveRustFavoriteBooks([], { getToken: async () => null }),
    { message: "No se pudo abrir tu biblioteca.", status: 400 });
  await assert.rejects(saveRustProfileBio("x", answer(500, { error: "No se pudo guardar la descripción." })),
    { message: "No se pudo guardar la descripción.", status: 500 });
});
