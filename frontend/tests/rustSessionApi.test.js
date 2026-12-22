import test from "node:test";
import assert from "node:assert/strict";
import {
  createRustClub, finishRustClubReading, startRustClubReading,
  awardRustClubBookmark, createRustClubMeeting, deleteRustClub, deleteRustClubMeeting, removeRustClubMember,
  replaceRustClubChapters, revokeRustClubBookmark, saveRustClubPlan, saveRustClubSettings, setRustClubMemberRole,
  updateRustClubMeeting,
  createRustClubPost, joinRustClub, joinRustClubByCode, leaveRustClub, markRustClubRead, moderateRustClubPost,
  saveRustClubProgress, toggleRustClubReaction,
  deleteRustBookReview, fetchRustBookReviews, fetchRustClubDetail, fetchRustClubsHub, fetchRustMyLibrary, removeRustBook,
  saveRustBookProgress, saveRustBookReview, saveRustBookScore, saveRustBookStatus,
} from "../src/lib/rustSessionApi.js";

const TOKEN = "aaa.bbb.ccc";
const reviews = {
  authenticated: true, summary: { total_ratings: 0 }, reviews: [], my_review: null,
  insights: { vibes: [] }, suggestions: {}, options: { vibes: [] },
};

function fakeFetch(routes, calls = []) {
  return async (url, options) => {
    calls.push({ url, ...options });
    const key = `${options.method} ${url}`;
    const [status, body] = routes[key] ?? [404, { error: "no route" }];
    return new Response(typeof body === "string" ? body : JSON.stringify(body), { status });
  };
}

test("library reads send the session token and keep the original row shape", async () => {
  const calls = [];
  const fetchImpl = fakeFetch({
    "GET /api/me/library": [200, { ok: true, profile: { legacy_id: 1 }, items: [{ book_id: "b", book: { title: "T" } }], counts: { all: 1 } }],
  }, calls);
  const result = await fetchRustMyLibrary({ getToken: async () => TOKEN, fetchImpl });
  assert.equal(calls[0].headers.Authorization, `Bearer ${TOKEN}`);
  assert.equal(calls[0].credentials, "same-origin");
  assert.deepEqual(result.items[0].books, { title: "T" });
  assert.deepEqual(result.items[0].book, { title: "T" });
});

test("writes need a session and never call Rust without one", async () => {
  const calls = [];
  const fetchImpl = fakeFetch({}, calls);
  const options = { getToken: async () => null, fetchImpl };
  for (const write of [
    () => saveRustBookStatus("b", "reading", options),
    () => saveRustBookProgress("b", { progress: 10 }, options),
    () => saveRustBookScore("b", 4, options),
    () => removeRustBook("b", options),
    () => saveRustBookReview("b", { score: 4 }, options),
    () => deleteRustBookReview("b", "all", options),
  ]) {
    await assert.rejects(write, (error) => error.status === 401);
  }
  assert.equal(calls.length, 0);
});

test("writes use the expected method, encoded path and body", async () => {
  const calls = [];
  const item = { ok: true, item: { book_id: "a/b", status: "completed" } };
  const fetchImpl = fakeFetch({
    "PUT /api/me/library/a%2Fb/status": [200, item],
    "PUT /api/me/library/a%2Fb/progress": [200, item],
    "PUT /api/me/library/a%2Fb/score": [200, item],
    "DELETE /api/me/library/a%2Fb": [200, { ok: true, book_id: "a/b" }],
  }, calls);
  const options = { getToken: async () => TOKEN, fetchImpl };
  assert.deepEqual(await saveRustBookStatus("a/b", "completed", options), item);
  await saveRustBookProgress("a/b", { progress: 50, progress_mode: "percentage" }, options);
  await saveRustBookScore("a/b", 4, options);
  assert.deepEqual(await removeRustBook("a/b", options), { ok: true, book_id: "a/b" });
  assert.deepEqual(calls.map((c) => JSON.parse(c.body ?? "null")), [
    { status: "completed" }, { progress: 50, progress_mode: "percentage" }, { score: 4 }, null,
  ]);
  assert.ok(calls.slice(0, 3).every((c) => c.headers["Content-Type"] === "application/json"));
});

test("Rust error messages and status codes reach the interface", async () => {
  const fetchImpl = fakeFetch({
    "PUT /api/me/reviews/b": [403, { error: "Podrás escribir una reseña cuando termines el libro." }],
    "PUT /api/me/library/b/score": [502, "upstream stack trace"],
  });
  const options = { getToken: async () => TOKEN, fetchImpl };
  await assert.rejects(() => saveRustBookReview("b", { score: 4, review: "x" }, options),
    (error) => error.status === 403 && error.message === "Podrás escribir una reseña cuando termines el libro.");
  await assert.rejects(() => saveRustBookScore("b", 4, options),
    (error) => error.message === "No se pudo guardar la puntuación." && !error.message.includes("stack"));
});

test("malformed responses are errors, never empty data", async () => {
  const options = (body) => ({ getToken: async () => TOKEN, fetchImpl: fakeFetch({
    "GET /api/me/library": [200, body], "GET /api/books/b/reviews": [200, body],
  }) });
  await assert.rejects(() => fetchRustMyLibrary(options({ ok: true, items: "x", counts: {} })), /No se pudo cargar tu biblioteca/);
  await assert.rejects(() => fetchRustBookReviews("b", options({ reviews: [] })), /No se pudieron cargar las reseñas/);
});

test("visitors read reviews without a token; saving returns refreshed reviews", async () => {
  const calls = [];
  const fetchImpl = fakeFetch({
    "GET /api/books/b/reviews": [200, reviews],
    "PUT /api/me/reviews/b": [200, { ok: true, book_id: "b", message: "Tu reseña se ha guardado correctamente." }],
    "DELETE /api/me/reviews/b?target=rating": [200, { ok: true, book_id: "b", message: "Tu puntuación se ha borrado." }],
  }, calls);
  await fetchRustBookReviews("b", { getToken: async () => null, fetchImpl });
  assert.equal(calls[0].headers.Authorization, undefined);

  const options = { getToken: async () => TOKEN, fetchImpl };
  const saved = await saveRustBookReview("b", { score: 5, review: "Bien" }, options);
  assert.equal(saved.message, "Tu reseña se ha guardado correctamente.");
  assert.equal(saved.authenticated, true);
  const deleted = await deleteRustBookReview("b", "rating", options);
  assert.equal(deleted.message, "Tu puntuación se ha borrado.");
  assert.deepEqual(calls.map((c) => `${c.method} ${c.url}`), [
    "GET /api/books/b/reviews",
    "PUT /api/me/reviews/b", "GET /api/books/b/reviews",
    "DELETE /api/me/reviews/b?target=rating", "GET /api/books/b/reviews",
  ]);
});

test("clubs hub keeps the original keys and rejects malformed data", async () => {
  const calls = [];
  const fetchImpl = fakeFetch({
    "GET /api/me/clubs": [200, { ok: true, profile: { id: "u" }, myClubs: [{ id: 1 }], discoverClubs: [] }],
  }, calls);
  const hub = await fetchRustClubsHub({ getToken: async () => TOKEN, fetchImpl });
  assert.deepEqual(hub, { profile: { id: "u" }, myClubs: [{ id: 1 }], discoverClubs: [] });
  assert.equal(calls[0].headers.Authorization, `Bearer ${TOKEN}`);
  const bad = fakeFetch({ "GET /api/me/clubs": [200, { ok: true, myClubs: {} }] });
  await assert.rejects(() => fetchRustClubsHub({ getToken: async () => TOKEN, fetchImpl: bad }), /No se pudieron cargar los clubes/);
  await assert.rejects(() => fetchRustClubsHub({ getToken: async () => null, fetchImpl: bad }), (error) => error.status === 401);
});

test("club detail drops the ok flag and validates the id and shape", async () => {
  const calls = [];
  const fetchImpl = fakeFetch({
    "GET /api/me/clubs/5": [200, { ok: true, club: { id: 5 }, members: [], posts: [{ id: 1, locked: true }] }],
  }, calls);
  const detail = await fetchRustClubDetail("5", { getToken: async () => TOKEN, fetchImpl });
  assert.deepEqual(detail, { club: { id: 5 }, members: [], posts: [{ id: 1, locked: true }] });
  await assert.rejects(() => fetchRustClubDetail("../x", { getToken: async () => TOKEN, fetchImpl }), (error) => error.status === 400);
  const bad = fakeFetch({ "GET /api/me/clubs/5": [200, { ok: true, club: null }] });
  await assert.rejects(() => fetchRustClubDetail(5, { getToken: async () => TOKEN, fetchImpl: bad }), /No se pudo abrir el club/);
  assert.equal(calls.length, 1);
});

test("club actions use the expected routes and keep the original results", async () => {
  const calls = [];
  const ok = [200, { ok: true }];
  const fetchImpl = fakeFetch({
    "PUT /api/me/clubs/7/membership": ok,
    "DELETE /api/me/clubs/7/membership": ok,
    "POST /api/me/clubs/join": [200, { ok: true, club_id: 7 }],
    "PUT /api/me/clubs/7/progress": ok,
    "PUT /api/me/clubs/7/read": ok,
    "POST /api/me/clubs/7/posts": [200, { ok: true, id: 88 }],
    "POST /api/me/club-posts/9/reaction": [200, { ok: true, active: false }],
    "PUT /api/me/club-posts/9/moderation": ok,
  }, calls);
  const options = { getToken: async () => TOKEN, fetchImpl };
  assert.equal(await joinRustClub("7", " AB ", options), true);
  assert.equal(await leaveRustClub(7, options), true);
  assert.equal(await joinRustClubByCode("AB", options), 7);
  assert.equal(await saveRustClubProgress(7, { currentChapter: 2, currentPage: 40, progress: 10 }, options), true);
  assert.equal(await markRustClubRead(7, options), true);
  assert.deepEqual(await createRustClubPost(7, { channel: "general", content: "Hola", parentPostId: "5" }, options), { id: 88 });
  assert.equal(await toggleRustClubReaction(9, "leaf", options), false);
  assert.equal(await moderateRustClubPost(9, "safe", options), true);
  assert.deepEqual(JSON.parse(calls[0].body), { invite_code: "AB" });
  assert.deepEqual(JSON.parse(calls[3].body), { current_chapter: 2, current_page: 40, progress: 10 });
  assert.equal(JSON.parse(calls[5].body).parent_post_id, 5);
});

test("club actions reject bad ids before calling Rust and show its messages", async () => {
  const calls = [];
  const fetchImpl = fakeFetch({ "PUT /api/me/clubs/7/membership": [400, { error: "El código de invitación no es válido." }] }, calls);
  const options = { getToken: async () => TOKEN, fetchImpl };
  await assert.rejects(leaveRustClub("7/otro", options), (error) => error.status === 400);
  assert.equal(calls.length, 0);
  await assert.rejects(joinRustClub(7, "x", options), /código de invitación/);
});

test("club management uses the expected routes, bodies and results", async () => {
  const calls = [];
  const ok = [200, { ok: true }];
  const fetchImpl = fakeFetch({
    "POST /api/me/clubs/7/meetings": [200, { ok: true, id: 3 }],
    "PUT /api/me/club-meetings/3": ok,
    "DELETE /api/me/club-meetings/3": ok,
    "PUT /api/me/clubs/7/members/u-1": ok,
    "DELETE /api/me/clubs/7/members/u-1": ok,
    "PUT /api/me/clubs/7/settings": ok,
    "PUT /api/me/clubs/7/chapters": ok,
    "PUT /api/me/clubs/7/plan": ok,
    "POST /api/me/clubs/7/bookmarks": [200, { ok: true, id: 12 }],
    "DELETE /api/me/club-bookmarks/12": ok,
    "DELETE /api/me/clubs/7": ok,
  }, calls);
  const options = { getToken: async () => TOKEN, fetchImpl };
  const values = { title: "Cita", startsAt: "2027-01-01T10:00:00Z", endsAt: "", location: "", description: "", eventType: "debate" };
  assert.deepEqual(await createRustClubMeeting(7, values, options), { id: 3 });
  assert.equal(await updateRustClubMeeting(3, values, options), true);
  assert.equal(await deleteRustClubMeeting(3, options), true);
  assert.equal(await setRustClubMemberRole(7, "u-1", "moderator", options), true);
  assert.equal(await removeRustClubMember(7, "u-1", options), true);
  assert.equal(await saveRustClubSettings(7, { name: "Club", visibility: "private", rules: ["Respeto"] }, options), true);
  assert.equal(await replaceRustClubChapters(7, [{ title: "Uno", end_page: 20 }], options), true);
  assert.equal(await saveRustClubPlan(7, { enabled: true, unlockedChapter: 2, nextUnlockAt: "", intervalDays: 7, chaptersPerPeriod: 1 }, options), true);
  assert.equal(await awardRustClubBookmark(7, "u-1", "Constancia", "", options), 12);
  assert.equal(await revokeRustClubBookmark(12, options), true);
  assert.equal(await deleteRustClub(7, options), true);
  const bodies = calls.map((item) => item.body && JSON.parse(item.body));
  assert.deepEqual(bodies[0], { title: "Cita", starts_at: "2027-01-01T10:00:00Z", ends_at: null, location: "", description: "", event_type: "debate" });
  assert.equal(bodies[5].visibility, "private");
  assert.equal(bodies[7].next_unlock_at, null);
});

test("creating a club and changing its reading keep the original results", async () => {
  const calls = [];
  const fetchImpl = fakeFetch({
    "POST /api/me/clubs": [200, { ok: true, club: { id: 7, name: "Mesa" } }],
    "POST /api/me/clubs/7/start-reading": [200, { ok: true, reading_id: 31 }],
    "POST /api/me/clubs/7/finish-reading": [200, { ok: true, reading_id: 32 }],
  }, calls);
  const options = { getToken: async () => TOKEN, fetchImpl };
  const club = { name: "Mesa", visibility: "private", bookId: "b", chapterCount: 12 };
  assert.deepEqual(await createRustClub(club, options), { id: 7, name: "Mesa" });
  assert.equal(await startRustClubReading(7, { bookId: "b", chapterCount: 5 }, options), 31);
  assert.equal(await finishRustClubReading(7, { nextBookId: "", chapterCount: 5 }, options), 32);
  const bodies = calls.map((item) => JSON.parse(item.body));
  assert.deepEqual(bodies[0], { name: "Mesa", visibility: "private", book_id: "b", chapter_count: 12, next_meeting_at: null });
  assert.equal(bodies[2].next_book_id, null);
});
