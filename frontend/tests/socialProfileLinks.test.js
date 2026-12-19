import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import * as React from "react";
import ts from "typescript";
import ProfileLink from "../src/ProfileLink.js";

const require = createRequire(import.meta.url);
const id = "12345678-1234-4234-8234-123456789abc";
const otherId = "22345678-1234-4234-8234-123456789abc";

// Inject only hooks and service boundaries: JSX and ProfileLink execute unchanged.
function loadComponent(file, states = [], services = {}, extraExport = "") {
  let index = 0;
  const source = readFileSync(new URL(`../src/${file}`, import.meta.url), "utf8");
  const output = ts.transpileModule(`${source}\n${extraExport}`, {
    compilerOptions: { jsx: ts.JsxEmit.ReactJSX, module: ts.ModuleKind.CommonJS },
    fileName: file,
  }).outputText;
  const exports = {};
  const injectedRequire = (name) => {
    if (name === "react") return {
      ...React,
      useState(initial) {
        const value = index < states.length ? states[index] : initial;
        index += 1;
        return [value, () => {}];
      },
      useRef: () => ({ current: null }),
      useEffect() {},
    };
    if (name === "react/jsx-runtime") return require(name);
    if (name === "./ProfileLink.js") return { __esModule: true, default: ProfileLink };
    if (name === "./api.js") return { publicUrl: (path) => `/${path}` };
    return services[name] || {};
  };
  new Function("require", "exports", output)(injectedRequire, exports);
  return exports;
}

function nodes(tree) {
  if (!tree || typeof tree !== "object") return [];
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  return [tree, ...nodes(tree.props?.children)];
}

function clickLink(link) {
  const anchor = ProfileLink(link.props);
  anchor.props.onClick({ button: 0, preventDefault() {}, stopPropagation() {} });
  return anchor;
}

test("circle reader name opens reader UUID while existing avatar/book controls stay independent", () => {
  const selected = [];
  const books = [];
  const reader = { id, username: "lectora", display_name: "Lectora", current_book: { title: "Libro", progress: 25 } };
  const { CircleReader } = loadComponent("PerfilSupabaseImpl.jsx", [], {}, "export { CircleReader };");
  const tree = nodes(CircleReader({ reader, onSelectProfile: (...args) => selected.push(args), onSelectBook: (book) => books.push(book) }));
  const name = tree.find((node) => node.type === ProfileLink);
  assert.ok(name, "reader name must link to the profile");
  assert.equal(clickLink(name).props.href, `?profile=${id}`);
  const avatar = tree.find((node) => node.props?.className === "profile-circle-avatar-button");
  assert.equal(avatar.type, "button");
  avatar.props.onClick();
  tree.find((node) => node.props?.className === "profile-circle-book-link").props.onClick();
  assert.deepEqual(selected, [[id, null], [id]]);
  assert.deepEqual(books, [reader.current_book]);
});

test("friend result and following avatars/names open their own UUID without invoking own-profile navigation", () => {
  const selected = [];
  let ownOpened = 0;
  const friend = { id: otherId, display_name: "Amiga" };
  const result = { id, display_name: "Resultado" };
  const Component = loadComponent("AddFriendsImpl.jsx", [null, [friend], "", result, "", "", false]).default;
  const tree = nodes(Component({ onOpenProfile: () => { ownOpened += 1; }, onSelectProfile: (...args) => selected.push(args) }));
  const links = tree.filter((node) => node.type === ProfileLink);
  assert.equal(links.length, 4, "each avatar and name needs its own profile link");
  for (const profileId of [id, otherId]) {
    const pair = links.filter((node) => node.props.profileId === profileId);
    assert.equal(pair.length, 2);
    assert.ok(pair.some((node) => node.props.children.type === "img"));
    for (const link of pair) assert.equal(clickLink(link).props.href, `?profile=${profileId}`);
  }
  assert.deepEqual(selected, [[id, null], [id, null], [otherId, null], [otherId, null]]);
  assert.equal(ownOpened, 0);
  const back = tree.find((node) => node.type === "button" && node.props.children === "Volver a Mi rincón");
  back.props.onClick();
  assert.equal(ownOpened, 1);
  assert.equal(tree.filter((node) => node.type === "button" && ["Seguir", "Siguiendo"].includes(node.props.children)).length, 2);
});

test("notification identities open actor profiles while the notification action remains separate", () => {
  const opened = [];
  const notification = { id: "notice-1", actor_id: id, actor_name: "kis", actor_avatar: "/avatar.png", type: "reply", read_at: "2026-01-01" };
  const Component = loadComponent("NotificationBell.jsx", [true, false, true, [notification], 0, "", false]).default;
  const tree = nodes(Component({ userId: otherId, onOpenProfile: (...args) => opened.push(args) }));
  const links = tree.filter((node) => node.type === ProfileLink);
  assert.equal(links.length, 2);
  for (const link of links) {
    assert.equal(link.props.profileId, id);
    assert.equal(clickLink(link).props.href, `?profile=${id}`);
  }
  assert.deepEqual(opened, [[id], [id]]);
  function check(node, insideButton = false) {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) return node.forEach((item) => check(item, insideButton));
    assert.ok(!(insideButton && node.type === ProfileLink));
    check(node.props?.children, insideButton || node.type === "button");
  }
  check(tree);
});
