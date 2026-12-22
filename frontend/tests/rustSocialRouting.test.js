import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import { getRustNotifications, markRustNotificationsRead, followRustProfile } from "../src/lib/rustSocialApi.js";

const OTHER = "22222222-2222-4222-8222-222222222222";

// Compila el módulo real; solo Supabase es un doble de prueba.
async function libModule(file, enabled) {
  const result = await build({
    configFile: false,
    envDir: fileURLToPath(new URL("../../rust/.local/test-empty-env", import.meta.url)),
    logLevel: "silent",
    define: { "import.meta.env.VITE_RUST_SOCIAL": JSON.stringify(enabled ? "true" : "false") },
    plugins: [{
      name: "social-routing-test-services",
      enforce: "pre",
      resolveId: (source) => (source === "./supabase.js" ? "\0social-test:supabase" : null),
      load: (id) => (id === "\0social-test:supabase" ? `export const supabase = {
        auth: {
          getSession: async () => ({ data: { session: { access_token: "aaa.bbb.ccc" } } }),
          getUser: async () => { globalThis.__socialTestLog.push("getUser"); return { data: { user: null } }; },
        },
        rpc: async (name) => { globalThis.__socialTestLog.push(name); return { data: [] }; },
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

async function withFetch(fake, run) {
  const originalFetch = globalThis.fetch;
  globalThis.fetch = fake;
  globalThis.__socialTestLog = [];
  try {
    await run();
  } finally {
    globalThis.fetch = originalFetch;
    delete globalThis.__socialTestLog;
  }
}

test("the opt-in build sends friends and notifications to Rust with the same shapes", async () => {
  const calls = [];
  const answers = {
    "/api/me/social/profile": { profile: { id: "yo" } },
    "/api/me/social/search?code=LIB-AB12": { profile: null },
    "/api/me/social/following": { items: [{ id: OTHER }] },
    [`/api/me/social/following/${OTHER}`]: {},
    [`/api/me/social/connections/${OTHER}?direction=followers`]: { items: [] },
    "/api/me/social/notifications?limit=40": { available: true, notifications: [{ id: "n1", type: "x" }], unreadCount: 3 },
    "/api/me/social/notifications/read": { available: true, count: 1 },
  };
  await withFetch(async (url, options) => {
    calls.push([options.method, url, options.body]);
    return new Response(JSON.stringify({ ok: true, ...answers[url] }));
  }, async () => {
    const friends = await libModule("friendsApi.js", true);
    const notices = await libModule("notificationsApi.js", true);
    assert.deepEqual(await friends.getMySocialProfile(), { id: "yo" });
    assert.equal(await friends.searchProfileByFriendCode(" lib-ab 12 "), null);
    await assert.rejects(friends.searchProfileByFriendCode("  "), /Introduce un Código Librélula/);
    assert.deepEqual(await friends.getFollowingProfiles(), [{ id: OTHER }]);
    assert.equal(await friends.followProfile(OTHER), true);
    assert.equal(await friends.unfollowProfile(OTHER), true);
    assert.deepEqual(await friends.getProfileConnections(OTHER, "otra"), []);
    assert.deepEqual(await friends.getProfileConnections(""), []);
    const list = await notices.getNotifications();
    assert.deepEqual([list.available, list.unreadCount, list.notifications[0].type, list.notifications[0].actor_name], [true, 3, "like", "Alguien"]);
    assert.deepEqual(await notices.markNotificationsRead([" n1 ", "n1"]), { available: true, count: 1 });
    assert.deepEqual(calls.map(([method]) => method), ["GET", "GET", "GET", "PUT", "DELETE", "GET", "GET", "PUT"]);
    assert.equal(calls.at(-1)[2], JSON.stringify({ ids: ["n1"] }));
    assert.deepEqual(globalThis.__socialTestLog, []);
  });
});

test("the default build keeps the original Supabase calls", async () => {
  await withFetch(async () => { throw new Error("Rust must not be called in the default build"); }, async () => {
    const friends = await libModule("friendsApi.js", false);
    const notices = await libModule("notificationsApi.js", false);
    await assert.rejects(friends.getMySocialProfile(), /Inicia sesión para añadir amigos/);
    assert.deepEqual(await friends.getProfileConnections(OTHER), []);
    assert.deepEqual(await notices.markNotificationsRead(), { available: false, count: 0 });
    assert.deepEqual(globalThis.__socialTestLog, ["getUser", "profile_social_connections", "getUser"]);
  });
});

test("without a session or with a bad answer the adapter behaves like the web", async () => {
  const anonymous = { getToken: async () => null };
  assert.deepEqual(await getRustNotifications(40, anonymous), { available: false, notifications: [], unreadCount: 0 });
  assert.deepEqual(await markRustNotificationsRead([], anonymous), { available: false, count: 0 });
  await assert.rejects(followRustProfile(OTHER, anonymous), /Inicia sesión para añadir amigos/);
  await assert.rejects(followRustProfile("..", anonymous), /No se pudo añadir a esta persona/);
  const broken = { getToken: async () => "aaa.bbb.ccc", fetchImpl: async () => new Response(JSON.stringify({ ok: true })) };
  await assert.rejects(getRustNotifications(40, broken), /No se pudieron cargar las notificaciones/);
});
