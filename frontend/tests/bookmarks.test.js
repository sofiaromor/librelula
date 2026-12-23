import test from "node:test";
import assert from "node:assert/strict";
import { BOOKMARKS, bestStreak, bookmarkCollection, clubBookmark, lostClubBookmark, mergeBookmarkStates, normalizeShowcase, resolveBookmark, showcaseItems } from "../src/lib/bookmarks.js";

const unlocked = (overview, kept) => bookmarkCollection(overview, kept).filter((item) => item.unlocked).map((item) => item.id);
const days = (...points) => points.map((value) => ({ points: value }));

test("una cuenta nueva solo tiene la cinta clásica", () => {
  assert.deepEqual(unlocked({}), ["clasico"]);
  assert.deepEqual(unlocked(undefined), ["clasico"]);
});

test("los libros terminados desbloquean justo al llegar al objetivo", () => {
  assert.deepEqual(unlocked({ shelfCounts: { completed: 9 } }), ["clasico", "gato"]);
  assert.deepEqual(unlocked({ shelfCounts: { completed: 10 } }), ["clasico", "gato", "herbario"]);
  assert.deepEqual(unlocked({ shelfCounts: { completed: 50 } }), ["clasico", "gato", "herbario", "torre"]);
  const tower = bookmarkCollection({ shelfCounts: { completed: 32 } }).find((item) => item.id === "torre");
  assert.deepEqual([tower.current, tower.goal], [32, 50]);
});

test("cuenta la mejor racha, no solo la actual, y no la pierde", () => {
  assert.equal(bestStreak({ streak: 2, activityDays: days(1, 1, 1, 0, 2, 1) }), 3);
  assert.deepEqual(unlocked({ activityDays: days(...Array(7).fill(1), 0) }), ["clasico", "luna"]);
  assert.deepEqual(unlocked({ streak: 0 }, ["luna"]), ["clasico", "luna"]);
});

test("solo cuentan las reseñas escritas, no las puntuaciones", () => {
  const books = (notes) => Array.from({ length: 5 }, () => ({ score: 5, notes }));
  assert.deepEqual(unlocked({ shelfBooks: books(" ") }), ["clasico"]);
  assert.deepEqual(unlocked({ shelfBooks: books("Precioso") }), ["clasico", "pluma"]);
});

test("los marcapáginas del club se suman con su nombre", () => {
  const items = bookmarkCollection({ clubAchievements: [{ id: 12, label: "Reina del debate", club: { name: "Lectoras" } }] });
  assert.equal(items.length, BOOKMARKS.length + 1);
  assert.deepEqual(resolveBookmark(items.at(-1)), { id: "club:12", name: "Reina del debate", how: "Lectoras" });
  assert.equal(items.find((item) => item.id === "te").unlocked, true);
});

test("un valor guardado desconocido vuelve a la cinta clásica", () => {
  for (const value of [null, "otro", { id: "club:x" }, { id: "__proto__" }]) assert.equal(resolveBookmark(value).id, "clasico");
});

test("entre dispositivos manda la última elección y se suma lo conseguido", () => {
  const merged = mergeBookmarkStates({ chosen: "gato", kept: ["gato"], at: 1 }, null, { chosen: "luna", kept: ["luna", "gato"], at: 2 });
  assert.equal(merged.chosen.id, "luna");
  assert.deepEqual(merged.kept.sort(), ["gato", "luna"]);
  assert.equal(mergeBookmarkStates().chosen.id, "clasico");
});

test("detecta un marcapáginas del club retirado", () => {
  const chosen = clubBookmark({ id: 3, label: "Alma" });
  assert.equal(lostClubBookmark(chosen, []), true);
  assert.equal(lostClubBookmark(chosen, [{ id: 3 }]), false);
  assert.equal(lostClubBookmark(chosen, Array.from({ length: 12 }, (_, id) => ({ id: id + 20 }))), false);
  assert.equal(lostClubBookmark({ id: "gato" }, []), false);
});

test("los géneros se reconocen en los formatos del catálogo", () => {
  const book = (genre, extra) => ({ status: "completed", genre, ...extra });
  const three = [book('["Terror"]'), book("Terror"), book('["Fantasía","Terror"]')];
  assert.deepEqual(unlocked({ shelfBooks: three }), ["clasico", "fantasma"]);
  assert.deepEqual(unlocked({ shelfBooks: three.map((item) => ({ ...item, status: "planned" })) }), ["clasico"]);
  const varied = ["Fantasía", "Romance", "Humor", "Terror", "Juvenil"].map((genre) => book(genre));
  assert.deepEqual(unlocked({ shelfBooks: varied }), ["clasico", "brujula"]);
});

test("sagas, libros largos, páginas, autores y puntuaciones", () => {
  const books = (length, make) => ({ shelfBooks: Array.from({ length }, (_, i) => ({ status: "completed", ...make(i) })) });
  assert.deepEqual(unlocked(books(3, () => ({ saga_name: "Empíreo" }))), ["clasico", "corona"]);
  assert.deepEqual(unlocked(books(3, (i) => ({ saga_name: `Saga ${i}` }))), ["clasico"]);
  assert.deepEqual(unlocked(books(1, () => ({ pages: 599 }))), ["clasico"]);
  assert.deepEqual(unlocked(books(1, () => ({ pages: 600 }))), ["clasico", "ballena"]);
  assert.deepEqual(unlocked(books(15, (i) => ({ author: `Autora ${i}` }))), ["clasico", "zorro"]);
  assert.deepEqual(unlocked(books(25, () => ({ score: 3 }))), ["clasico", "constelacion"]);
  assert.deepEqual(unlocked({ stats: { pages_read: 10000 } }), ["clasico", "faro"]);
});

test("todos los marcapáginas tienen un dibujo y un identificador válido", async () => {
  const { readFileSync } = await import("node:fs");
  const art = readFileSync(new URL("../src/BookmarkArt.jsx", import.meta.url), "utf8").split("const ART = ")[1];
  const ids = BOOKMARKS.map((item) => item.id);
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ids) {
    assert.match(art, new RegExp(`\\b${id}: `));
    assert.deepEqual(normalizeShowcase([id]), [id]);
  }
});

test("la vitrina limita y limpia lo guardado", () => {
  assert.deepEqual(normalizeShowcase(["gato", "gato", 7, "<b>", "Luna", "club:", "club:12", "te", "faro", "buho", "rosa"]), ["gato", "club:12", "te", "faro", "buho"]);
  assert.deepEqual(normalizeShowcase("gato"), []);
});

test("la vitrina enseña lo elegido y, si no hay nada, lo conseguido", () => {
  const items = bookmarkCollection({ shelfCounts: { completed: 10 }, clubAchievements: [{ id: 3, label: "Alma" }] });
  const ids = (showcase) => showcaseItems(items, showcase).map((item) => item.id);
  assert.deepEqual(ids(["herbario", "club:3", "club:99"]), ["herbario", "club:3"]);
  assert.deepEqual(ids([]), ["club:3", "te", "herbario", "gato", "clasico"]);
  assert.deepEqual(ids(["club:99"]), ["club:3", "te", "herbario", "gato", "clasico"]);
});
