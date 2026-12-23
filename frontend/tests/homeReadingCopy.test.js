import test from "node:test";
import assert from "node:assert/strict";
import { clearHomeReadingCopy, readHomeReadingCopy, saveHomeReadingCopy } from "../src/lib/homeReadingCopy.js";

function memory() {
  const values = new Map();
  return {
    values,
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, value),
    removeItem: (key) => values.delete(key),
  };
}

const overview = {
  profile: { id: "yo", username: "Lectora", email: "privado@example.test" },
  currentReadingBooks: [{ id: "b", title: "Libro", progress: 40 }],
};

test("Inicio recupera las últimas lecturas solo de la misma persona", () => {
  const store = memory();
  saveHomeReadingCopy(overview, store);
  assert.deepEqual(readHomeReadingCopy("yo", store).currentReadingBooks, overview.currentReadingBooks);
  assert.equal(readHomeReadingCopy("otra", store), null);
  assert.equal(readHomeReadingCopy(undefined, store), null);
  assert.ok(![...store.values.values()].join().includes("privado@"), "el correo no se guarda");
  clearHomeReadingCopy(store);
  assert.equal(readHomeReadingCopy("yo", store), null);
});

test("una copia caducada, rota o bloqueada no se usa ni rompe Inicio", () => {
  const store = memory();
  saveHomeReadingCopy(overview, store);
  const [key, raw] = [...store.values][0];
  store.setItem(key, JSON.stringify({ ...JSON.parse(raw), savedAt: Date.now() - 31 * 86_400_000 }));
  assert.equal(readHomeReadingCopy("yo", store), null);
  store.setItem(key, "{");
  assert.equal(readHomeReadingCopy("yo", store), null);
  const blocked = { getItem() { throw new Error("no"); }, setItem() { throw new Error("no"); }, removeItem() { throw new Error("no"); } };
  saveHomeReadingCopy(overview, blocked);
  clearHomeReadingCopy(blocked);
  assert.equal(readHomeReadingCopy("yo", blocked), null);
});
