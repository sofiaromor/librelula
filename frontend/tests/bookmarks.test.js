import test from "node:test";
import assert from "node:assert/strict";
import { BOOKMARKS, bestStreak, bookmarkCollection, clubBookmark, lostClubBookmark, mergeBookmarkStates, resolveBookmark } from "../src/lib/bookmarks.js";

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
