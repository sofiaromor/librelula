import test from "node:test";
import assert from "node:assert/strict";
import * as hero from "../src/heroColor.js";

async function withCoverPixels(rgb, run) {
  const previousImage = globalThis.Image;
  const previousDocument = globalThis.document;
  let requests = 0;
  globalThis.Image = class {
    naturalWidth = 4;
    naturalHeight = 4;
    set src(value) {
      assert.ok(value.startsWith("https://"));
      assert.equal(this.crossOrigin, "anonymous");
      requests += 1;
      queueMicrotask(() => this.onload?.());
    }
  };
  globalThis.document = {
    createElement: () => ({
      getContext: () => ({
        drawImage() {},
        getImageData: () => ({ width: 4, height: 4, data: Uint8ClampedArray.from(Array(16).fill([...rgb, 255]).flat()) }),
      }),
    }),
  };
  try { await run(() => requests); }
  finally { globalThis.Image = previousImage; globalThis.document = previousDocument; }
}

test("a book without a saved hero color gets its dominant cover color instead of gray", async () => {
  assert.equal(typeof hero.resolveBookHeroColor, "function", "Book detail needs a cover-derived fallback, not unconditional gray");
  await withCoverPixels([44, 76, 36], async () => {
    assert.equal(await hero.resolveBookHeroColor("https://images.example.test/hero-green.webp", ""), "#2C4C24");
  });
});

test("saved colors are normalized without whitespace that would hide the gray sentinel", () => {
  assert.equal(hero.normalizeHeroColor(" #4a4a52 "), hero.FALLBACK_HERO_COLOR);
});

test("an existing valid green color is preserved without requesting the image", async () => {
  await withCoverPixels([190, 25, 30], async (requests) => {
    assert.equal(await hero.resolveBookHeroColor("https://images.example.test/preserve-trenza.jpg", "#2c4c24"), "#2C4C24");
    assert.equal(requests(), 0);
  });
});

test("a previously stored gray fallback is recalculated from the actual cover", async () => {
  await withCoverPixels([36, 82, 44], async () => {
    assert.equal(await hero.resolveBookHeroColor("https://images.example.test/recover-gray.webp", " #4a4a52 "), "#24522C");
  });
});

test("invalid saved colors are replaced rather than used as CSS", async () => {
  await withCoverPixels([60, 30, 90], async () => {
    assert.equal(await hero.resolveBookHeroColor("https://images.example.test/invalid-saved.webp", "not-a-color"), "#3C1E5A");
  });
});

test("bright covers stay in their dominant hue instead of falling back to gray", async () => {
  await withCoverPixels([255, 255, 0], async () => {
    const color = await hero.resolveBookHeroColor("https://images.example.test/yellow-cover.webp", null);
    assert.notEqual(color, hero.FALLBACK_HERO_COLOR);
    const channels = [1, 3, 5].map((index) => Number.parseInt(color.slice(index, index + 2), 16));
    assert.equal(channels[0], channels[1]);
    assert.equal(channels[2], 0);
    assert.ok(0.299 * channels[0] + 0.587 * channels[1] + 0.114 * channels[2] <= hero.LUMINANCE_THRESHOLD);
  });
});

test("a missing or blocked image leaves a safe neutral fallback without rejection", async () => {
  assert.equal(await hero.resolveBookHeroColor("", ""), hero.FALLBACK_HERO_COLOR);
  const previousImage = globalThis.Image;
  const previousDocument = globalThis.document;
  globalThis.Image = class { set src(_value) { queueMicrotask(() => this.onerror?.()); } };
  globalThis.document = {};
  try {
    assert.equal(await hero.resolveBookHeroColor("https://images.example.test/blocked-hero.jpg", ""), hero.FALLBACK_HERO_COLOR);
  } finally { globalThis.Image = previousImage; globalThis.document = previousDocument; }
});
