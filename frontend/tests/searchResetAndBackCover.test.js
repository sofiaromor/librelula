import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (file) => readFileSync(new URL(`../src/${file}`, import.meta.url), "utf8");
const app = read("App.jsx");
const book3d = read("LibraryBook3D.jsx");

// Run the actual navigation handlers without starting a Supabase session.
function navigation(href, draft) {
  const handlers = app.slice(app.indexOf("  function closeNavigation()"), app.indexOf("  function openCollection("));
  const search = app.slice(app.indexOf("  function openNavBookSuggestion("), app.indexOf("  function openEditBook("));
  const openBook = app.slice(app.indexOf("  function openBookDetail("), app.indexOf("  function openReader("));
  const state = { draft, href, suggestions: ["old"], loading: true, suggestionsOpen: true, catalogKey: 0 };
  const noop = () => {};
  const params = {
    URL, navBookSearch: draft, page: "catalog",
    window: { location: { get href() { return state.href; } }, history: { replaceState: (_, __, url) => { state.href = String(url); } } },
    setNavBookSearch: (value) => { state.draft = value; },
    setNavBookSuggestions: (value) => { state.suggestions = value; },
    setNavBookSuggestionsOpen: (value) => { state.suggestionsOpen = value; },
    setNavBookSuggestionsLoading: (value) => { state.loading = value; },
    setCatalogSearchKey: (update) => { state.catalogKey = update(state.catalogKey); },
    setPage: (value) => { state.page = value; },
    ...Object.fromEntries(["NavOpen", "UserMenuOpen", "SelectedBook", "SelectedSaga", "SelectedCollection", "SelectedAuthor", "NewBookTitle", "DetailBackPage", "PublicCollectionsProfileId", "BookThreadTarget", "BookReviewIntent"].map((name) => [`set${name}`, noop])),
  };
  return { state, ...new Function(...Object.keys(params), `${handlers}${search}${openBook}\nreturn { openHome, openCatalog, openNavBookSuggestion, submitNavBookSearch };`)(...Object.values(params)) };
}

const url = "https://example.test/?q=Circe&page=4&genres=Fantas%C3%ADa";

test("submitting a search clears the header draft but transfers the term to catalog results", () => {
  const nav = navigation(url, "  Trenza  ");
  nav.submitNavBookSearch({ preventDefault() {} });
  assert.equal(nav.state.draft, "");
  assert.deepEqual(nav.state.suggestions, []);
  assert.equal(nav.state.loading, false);
  assert.equal(nav.state.suggestionsOpen, false);
  assert.equal(new URL(nav.state.href).searchParams.get("q"), "Trenza");
  assert.equal(nav.state.page, "catalog");
});

test("opening a suggestion leaves no stale draft and returning to catalog starts fresh", () => {
  const nav = navigation(url, "Cir");
  nav.openNavBookSuggestion({ id: "circe", title: "Circe" });
  assert.equal(nav.state.draft, "");
  assert.deepEqual(nav.state.suggestions, []);
  assert.equal(new URL(nav.state.href).searchParams.get("book"), "circe");
  nav.openCatalog();
  const after = new URL(nav.state.href).searchParams;
  assert.equal(after.get("q"), null);
  assert.equal(after.get("page"), null);
  assert.equal(after.get("genres"), "Fantasía");
});

test("the catalog button also resets a previous query while already in the catalog", () => {
  const nav = navigation(url, "Circe");
  nav.openCatalog();
  assert.equal(nav.state.draft, "");
  assert.equal(nav.state.catalogKey, 1);
  assert.equal(new URL(nav.state.href).searchParams.get("q"), null);
});

test("the 3D back shows only the synopsis, not another copy of the metadata", () => {
  const back = book3d.split('className="book3d-face is-back"')[1].split('className="book3d-face is-spine"')[0];
  assert.match(back, /book\.synopsis/);
  assert.doesNotMatch(back, /book\.(title|author)|Entre estas páginas/);
  assert.match(book3d.split('className="book3d-face is-spine"')[1], /book\.title/);
  assert.match(read("Book3DInspector.jsx"), /<summary>Leer sinopsis<\/summary>/);
});
