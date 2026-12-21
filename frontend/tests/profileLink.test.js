import test from "node:test";
import assert from "node:assert/strict";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ProfileLink from "../src/ProfileLink.js";
import { readFileSync } from "node:fs";

const profileId = "12345678-1234-4234-8234-123456789abc";

test("avatar and display name both link to the same actual reader profile", () => {
  const avatar = renderToStaticMarkup(createElement(ProfileLink, { profileId, username: "kis" }, createElement("img", { src: "/avatar.png", alt: "" })));
  const name = renderToStaticMarkup(createElement(ProfileLink, { profileId, username: "kis" }, "kis"));
  for (const html of [avatar, name]) {
    assert.ok(html.includes(`href="?profile=${profileId}"`));
    assert.ok(html.includes('aria-label="Abrir el perfil de kis"'));
  }
});

test("ordinary clicks use app navigation while modified clicks keep native link behavior", () => {
  const opened = [];
  const element = ProfileLink({ profileId, username: "kis", onOpenProfile: (...args) => opened.push(args), clubId: "club-7", children: "kis" });
  let prevented = false;
  let stopped = false;
  element.props.onClick({ button: 0, preventDefault() { prevented = true; }, stopPropagation() { stopped = true; } });
  assert.deepEqual(opened, [[profileId, "club-7"]]);
  assert.ok(prevented && stopped);
  element.props.onClick({ button: 0, ctrlKey: true, preventDefault() { assert.fail("Ctrl-click must open a new tab"); }, stopPropagation() {} });
  assert.equal(opened.length, 1);
});

test("missing and legacy numeric identifiers never open the wrong person's profile", () => {
  for (const id of [undefined, null, "", 12, "12", "javascript:alert(1)"]) {
    const element = ProfileLink({ profileId: id, username: "kis", children: "kis" });
    assert.equal(element.type, "span");
    assert.equal(element.props.href, undefined);
  }
});

test("home activity, comments and friend names use the shared profile link", () => {
  const source = readFileSync(new URL("../src/Inicio.jsx", import.meta.url), "utf8");
  const itemNameLinks = source.match(/<ProfileLink\b[^>]*profileId=\{item\.profile\.id\}[^>]*>\s*<strong>\{item\.profile\.username\}<\/strong>\s*<\/ProfileLink>/g) || [];
  assert.equal(itemNameLinks.length, 2);
  assert.match(source, /<ProfileLink\b[^>]*profileId=\{comment\.profile\.id\}[^>]*>\s*<strong>\{comment\.profile\.username\}<\/strong>\s*<\/ProfileLink>/);
});

test("application wires the same profile navigation into detail, friends and notification identities", () => {
  const source = readFileSync(new URL("../src/App.jsx", import.meta.url), "utf8");
  for (const [component, prop] of [["NotificationBell", "onOpenProfile"], ["AddFriends", "onSelectProfile"], ["BookDetail", "onSelectProfile"]]) {
    const tag = source.match(new RegExp(`<${component}\\b[\\s\\S]*?/>`))?.[0] || "";
    assert.ok(tag.includes(`${prop}={openUserProfile}`), `${component} must receive ${prop}`);
  }
});
