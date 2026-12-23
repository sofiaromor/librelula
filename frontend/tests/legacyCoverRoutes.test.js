import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

const config = JSON.parse(fs.readFileSync(new URL("../../vercel.json", import.meta.url), "utf8"));

test("legacy stored cover URLs resolve to the existing public covers directory", () => {
  const rule = config.rewrites?.find((item) => item.source === "/librelula/images/covers/:path*");
  assert.ok(rule, "Stored /librelula/images/covers URLs must not return 404 in production");
  assert.equal(rule.destination, "/images/covers/:path*");
  const filename = "manual_f91e6273c2c25f16.jpg";
  assert.equal(rule.destination.replace(":path*", filename), `/images/covers/${filename}`);
});

test("cover compatibility is scoped and retains the existing PHP entry redirects", () => {
  for (const rule of config.rewrites || []) {
    if (rule.destination === "/api/catalog") {
      // Servicios de Rust: solo rutas propias de la API, nunca páginas ni imágenes.
      assert.match(rule.source, /^\/(?:api\/(?:catalog|me|books|clubs|profiles|collections|notebook|explore|editor)(?:\/|$)|health$)/);
      continue;
    }
    assert.equal(rule.source, "/librelula/images/covers/:path*");
    assert.equal(rule.destination, "/images/covers/:path*");
  }
  for (const source of ["/index.php", "/librelula/index.php"]) {
    assert.ok(config.redirects.some((rule) => rule.source === source && rule.destination === "/" && rule.permanent === false));
  }
});

test("the published build enables every Rust switch within Vercel limits", () => {
  // Vercel rechaza el despliegue entero si buildCommand pasa de 256 caracteres.
  assert.ok(config.buildCommand.length <= 256);
  assert.match(config.buildCommand, /run build:vercel$/);
  const read = (path) => fs.readFileSync(new URL(path, import.meta.url), "utf8");
  const enabled = new Set([...read("../build.vercel.js").matchAll(/^ *"(VITE_RUST_[A-Z_]+)",/gm)].map((match) => match[1]));
  const lib = new URL("../src/lib/", import.meta.url);
  const used = fs.readdirSync(lib).filter((name) => /\.(js|ts)$/.test(name))
    .flatMap((name) => [...fs.readFileSync(new URL(name, lib), "utf8").matchAll(/import\.meta\.env\.(VITE_RUST_[A-Z_]+)/g)].map((match) => match[1]));
  assert.deepEqual([...new Set(used)].filter((flag) => !enabled.has(flag)), []);
});
