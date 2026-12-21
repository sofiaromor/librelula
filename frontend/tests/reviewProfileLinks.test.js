import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { suggestFromSynopsis } from "../src/lib/synopsisSuggestions.js";

const apiSource = readFileSync(new URL("../src/lib/bookReviewsApi.js", import.meta.url), "utf8");
const profileId = "12345678-1234-4234-8234-123456789abc";
const detailSource = readFileSync(new URL("../src/BookDetailImpl.jsx", import.meta.url), "utf8");

test("book detail links thread and review avatars and names with UUIDs and the app callback", () => {
  assert.match(detailSource, /import ProfileLink from "\.\/ProfileLink\.js"/);
  assert.match(detailSource, /function BookDetail\(\{[^}]*onSelectProfile/);
  for (const [id, name] of [["threadTarget.id", "threadTarget.username"], ["review.profile_id", "review.username"]]) {
    const links = [...detailSource.matchAll(/<ProfileLink\b([^>]*)>([\s\S]*?)<\/ProfileLink>/g)]
      .filter((match) => match[1].includes(`profileId={${id}}`));
    assert.ok(links.some((match) => match[2].includes("<img")), `${id}: avatar link`);
    assert.ok(links.some((match) => match[2].includes(`<strong>{${name}}</strong>`)), `${id}: name link`);
    for (const [, attributes] of links) {
      assert.ok(attributes.includes(`username={${name}}`));
      assert.ok(attributes.includes("onOpenProfile={onSelectProfile}"));
    }
  }
  assert.doesNotMatch(detailSource, /<ProfileLink\b[^>]*profileId=\{review\.user_id\}/);
});

test("profile navigation does not make the reader thread public or change its target", () => {
  assert.match(detailSource, /\{isLoggedIn && \(\s*<section className="book-progress-thread-section"/);
  assert.match(detailSource, /getBookProgressThread\(currentBook\.id, threadTarget\?\.id \|\| null\)/);
  assert.ok(detailSource.includes("Nunca aparece como contenido público."));
});

// Exercise the real API with only its Supabase transport replaced (no credentials).
function reviewApi({ profiles = [{ legacy_id: 7, id: profileId }], profileError = null, synopsis = "", vibes = [], atmosphere = [] } = {}) {
  const queries = [];
  const rows = [
    { id: 1, legacy_user_id: 7, score: 4, notes: "  Una reseña  ", started_at: "2026-01-01", finished_at: "2026-02-01" },
    { id: 2, legacy_user_id: 8, score: 3, notes: "", started_at: null, finished_at: null },
  ];
  const supabase = {
    auth: { async getUser() { return { data: { user: null }, error: null }; } },
    from(table) {
      const query = { table };
      queries.push(query);
      return {
        select(columns) { query.columns = columns; return this; },
        eq(column, value) { query.eq = [column, value]; return this; },
        in(column, values) { query.in = [column, values]; return this; },
        maybeSingle() { return this; },
        then(resolve, reject) {
          const data = {
            books: { id: "book-1", synopsis },
            user_books: rows,
            review_vibes: vibes,
            review_atmosphere: atmosphere,
            legacy_users: [{ legacy_id: 7, username: "Lectora", avatar: "avatar.png" }],
            profiles,
          }[table];
          return Promise.resolve({ data, error: table === "profiles" ? profileError : null }).then(resolve, reject);
        },
      };
    },
  };
  const source = apiSource.replace(/^import .*;$/gm, "").replaceAll("export async function", "async function");
  const api = new Function("supabase", "suggestFromSynopsis", `${source}\nreturn { getBookReviews };`)(supabase, suggestFromSynopsis);
  return { ...api, queries };
}

test("review API adds the RLS-visible profile UUID without replacing legacy ownership IDs or review fields", async () => {
  const api = reviewApi();
  const result = await api.getBookReviews({ bookId: "book-1" });
  assert.deepEqual(result.reviews[0], {
    user_id: 7, profile_id: profileId, username: "Lectora", avatar: "avatar.png", score: 4,
    review: "Una reseña", started_at: "2026-01-01", finished_at: "2026-02-01", is_mine: false,
  });
  assert.equal(result.reviews[1].user_id, 8);
  assert.equal(result.reviews[1].profile_id, null);
  assert.deepEqual(api.queries.find((query) => query.table === "profiles"), {
    table: "profiles", columns: "id, legacy_id", in: ["legacy_id", [7, 8]],
  });
  assert.deepEqual(result.summary, { avg_rating: 3.5, total_ratings: 2, total_reviews: 1, distribution: { 1: 0, 2: 0, 3: 1, 4: 1, 5: 0 }  });
});

test("the review API returns book-specific suggestions, keeping community atmosphere authoritative", async () => {
  const synopsis = "Los vampiros y una maldición acechan en una noche eterna.";
  const automatic = await reviewApi({ synopsis }).getBookReviews({ bookId: "book-1" });
  assert.equal(automatic.insights.source, "synopsis");
  assert.ok(automatic.insights.vibes.some(({ key }) => key === "dark"));
  const community = await reviewApi({ synopsis, atmosphere: [{ darkness: 20 }] }).getBookReviews({ bookId: "book-1" });
  assert.equal(community.insights.source, "community");
  assert.equal(community.insights.atmosphere.darkness, 20);
});

test("unresolved, denied and malformed profile mappings never fabricate review destinations", async () => {
  for (const options of [
    { profiles: [] },
    { profiles: [{ legacy_id: 7, id: profileId }], profileError: { code: "42501" } },
    ...[7, "7", "not-a-uuid", null].map((id) => ({ profiles: [{ legacy_id: 7, id }] })),
  ]) {
    const result = await reviewApi(options).getBookReviews({ bookId: "book-1" });
    assert.equal(result.reviews[0].profile_id, null);
    assert.equal(result.reviews[0].review, "Una reseña");
    assert.equal(result.reviews[0].user_id, 7);
    assert.equal(result.summary.total_ratings, 2);
  }
});
