import test from "node:test";
import assert from "node:assert/strict";
import { READING_CELEBRATION_EVENT, celebrateReadingProgress, leavesForAdvance } from "../src/lib/readingCelebration.js";

test("pasan más hojas cuanto mayor es el avance, con un tope", () => {
  assert.equal(leavesForAdvance(40, 41), 3);
  assert.equal(leavesForAdvance(40, 60), 5);
  assert.equal(leavesForAdvance(0, 100), 7);
  assert.equal(leavesForAdvance(60, 40), 3);
});

test("sin animación en pantalla el guardado no se queda esperando", async () => {
  await celebrateReadingProgress({ book: {}, previous: 1, progress: 2 }, new EventTarget());
  await celebrateReadingProgress({ book: {} }, undefined);
});

test("con animación espera a que termine y recibe el avance limpio", async () => {
  const target = new EventTarget();
  let detail;
  target.addEventListener(READING_CELEBRATION_EVENT, (event) => { event.preventDefault(); detail = event.detail; });
  let finished = false;
  const wait = celebrateReadingProgress({ book: { title: "Libro" }, previous: "12.4", progress: 140 }, target)
    .then(() => { finished = true; });
  await new Promise((resolve) => setTimeout(resolve, 5));
  assert.equal(finished, false);
  assert.deepEqual([detail.previous, detail.progress, detail.book.title], [12, 100, "Libro"]);
  detail.done();
  await wait;
  assert.equal(finished, true);
});
