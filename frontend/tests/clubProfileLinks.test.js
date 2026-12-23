import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import vm from "node:vm";
import ts from "typescript";
import * as React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ProfileLink from "../src/ProfileLink.js";
import * as bookmarks from "../src/lib/bookmarks.js";

// Compile the actual JSX in memory: no build files, API requests or effects.
const require = createRequire(import.meta.url);
const source = readFileSync(new URL("../src/ClubesLectura.jsx", import.meta.url), "utf8");
const names = ["ClubPost", "ClubComposer", "AvatarStack", "ClubChatAboutContent", "ClubShelfReadingDetail", "ClubShelf", "ClubInside", "ClubMembersPanel", "ClubChatList"];
let stateOverrides = new Map();
const hooks = {
  ...React,
  useState(initial) {
    const value = typeof initial === "function" ? initial() : initial;
    return [stateOverrides.has(value) ? stateOverrides.get(value) : value, () => {}];
  },
  useEffect() {},
  useMemo: (fn) => fn(),
  useCallback: (fn) => fn,
  useRef: (current) => ({ current }),
};
const module = { exports: {} };
const compiled = ts.transpileModule(`${source}\nexport { ${names.join(", ")} };`, {
  compilerOptions: { jsx: ts.JsxEmit.ReactJSX, module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
}).outputText;
vm.runInNewContext(compiled, {
  module, exports: module.exports,
  require(id) {
    if (id === "react") return hooks;
    if (id.endsWith("ProfileLink.js")) return ProfileLink;
    if (id === "./ClubsIcon.jsx") return () => null;
    if (id === "./api.js") return { publicUrl: (path) => `/${path}` };
    if (id.endsWith(".css") || id === "./lib/clubsApi.js" || id === "./lib/readingCelebration.js" || id === "./lib/bookmarksStore.js") return {};
    if (id === "./BookmarkArt.jsx" || id === "./useBookmarks.js") return () => null;
    if (id === "./lib/bookmarks.js") return bookmarks;
    return require(id);
  },
  console, Date, Set, Map,
});
const components = module.exports;
const id = "12345678-1234-4234-8234-123456789abc";
const replyId = "abcdefab-1234-4234-8234-123456789abc";
const clubId = "club-7";
const profile = { id: "legacy-wrong-id", username: "lectora", display_name: "Lectora" };
const post = { id: "post-1", user_id: id, profile, channel: "general", content: "Mensaje visible", created_at: "2026-01-01" };
function nodes(tree) {
  if (!tree || typeof tree !== "object") return [];
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  return [tree, ...nodes(tree.props?.children)];
}
function links(tree) { return nodes(tree).filter((node) => node.type === ProfileLink); }
function openLink(link, expectedId = id) {
  const calls = [];
  const element = ProfileLink({ ...link.props, onOpenProfile: (...args) => calls.push(args) });
  let prevented = false;
  let stopped = false;
  element.props.onClick({ button: 0, preventDefault() { prevented = true; }, stopPropagation() { stopped = true; } });
  assert.deepEqual(calls, [[expectedId, clubId]]);
  assert.ok(prevented && stopped);
}
function assertNoNestedInteractive(tree, inside = false) {
  if (!tree || typeof tree !== "object") return;
  if (Array.isArray(tree)) return tree.forEach((node) => assertNoNestedInteractive(node, inside));
  const interactive = tree.type === "button" || tree.type === "a" || tree.type === ProfileLink;
  assert.ok(!(inside && interactive), "interactive elements must not be nested");
  assertNoNestedInteractive(tree.props?.children, inside || interactive);
}

test("post avatar and author use the actual user UUID, including recursive replies", () => {
  const onOpenProfile = () => {};
  const tree = components.ClubPost({ post, currentChapter: 1, clubId, onOpenProfile, threadOpen: true,
    replies: [{ ...post, id: "reply-1", user_id: replyId }], replyCount: 1 });
  assert.equal(links(tree).length, 2);
  for (const link of links(tree)) {
    assert.equal(link.props.profileId, id);
    assert.equal(link.props.onOpenProfile, onOpenProfile);
    openLink(link);
  }
  const reply = nodes(tree).find((node) => node.type === components.ClubPost);
  assert.equal(reply.props.onOpenProfile, onOpenProfile);
  assert.equal(reply.props.clubId, clubId);
  for (const link of links(components.ClubPost(reply.props))) openLink(link, replyId);
  assertNoNestedInteractive(tree);
});

const data = {
  club: { id: clubId, name: "Club", rules: [], unlocked_chapter: 1 },
  membership: { user_id: id, current_chapter: 1, role: "member" },
  profile: { id }, members: [], chapters: [{ chapter_number: 1 }], posts: [post], meetings: [], library: [],
};

test("ClubInside passes the profile callback and club context to root posts and composer", () => {
  const onOpenProfile = () => {};
  const tree = components.ClubInside({ data, tab: "general", onOpenProfile });
  for (const component of [components.ClubPost, components.ClubComposer]) {
    const child = nodes(tree).find((node) => node.type === component);
    assert.equal(child.props.onOpenProfile, onOpenProfile);
    assert.equal(child.props.clubId, clubId);
  }
});

test("composer reply author opens their profile without cancelling or submitting the reply", () => {
  let cancelled = false;
  const tree = components.ClubComposer({ clubId, replyTo: post, onCancelReply: () => { cancelled = true; } });
  assert.equal(links(tree).length, 1);
  openLink(links(tree)[0]);
  assert.equal(cancelled, false);
  assertNoNestedInteractive(tree);
  nodes(tree).find((node) => node.props?.["aria-label"] === "Cancelar respuesta").props.onClick();
  assert.equal(cancelled, true);
});

test("future chapter posts expose neither author links nor message, while spoiler controls stay intact", () => {
  const props = { post: { ...post, channel: "chapter", chapter_number: 4, contains_spoilers: true }, currentChapter: 1, clubId };
  const locked = components.ClubPost(props);
  assert.equal(links(locked).length, 0);
  assert.doesNotMatch(renderToStaticMarkup(locked), /Mensaje visible|lectora/);
  const reveal = [];
  const spoiler = components.ClubPost({ ...props, currentChapter: 4, onReveal: (value) => reveal.push(value) });
  assert.doesNotMatch(renderToStaticMarkup(spoiler), /Mensaje visible/);
  nodes(spoiler).find((node) => node.props?.className === "club-spoiler-cover").props.onClick();
  assert.deepEqual(reveal, [post.id]);
});

test("member avatar stacks link each actual member without guessing profile IDs", () => {
  const tree = components.AvatarStack({ members: [{ user_id: id, profile }], clubId, onOpenProfile() {} });
  assert.equal(links(tree).length, 1);
  openLink(links(tree)[0]);
  assertNoNestedInteractive(tree);
});

test("completed club reading links both the reviewer's name and avatar", () => {
  const tree = components.ClubShelfReadingDetail({ reading: {
    id: "reading-1", book: { title: "Libro" }, participant_count: 1,
    reviews: [{ profile_id: id, profile, review: "Me gustó", score: 4 }],
  }, clubId, onOpenProfile() {} });
  assert.equal(links(tree).length, 2);
  links(tree).forEach((link) => openLink(link));
  assertNoNestedInteractive(tree);
});

test("club information forwards the profile callback and club context to avatars", () => {
  const callback = () => {};
  const tree = components.ClubChatAboutContent({ club: data.club, members: [], chapters: [], onOpenProfile: callback });
  const stack = nodes(tree).find((node) => node.type === components.AvatarStack);
  assert.equal(stack.props.onOpenProfile, callback);
  assert.equal(stack.props.clubId, clubId);
});

test("conversation picker never exposes authors or messages, locked chapters included", () => {
  const tree = components.ClubChatList({ club: data.club, members: [],
    chapters: [{ chapter_number: 4 }], currentChapter: 1, unlockedChapter: 4,
    posts: [post, { ...post, id: "hidden-post", user_id: replyId, profile: { username: "hidden-reader" }, channel: "chapter", chapter_number: 4 }],
    onOpenProfile() {}, onSelect() {},
  });
  assert.equal(links(tree).length, 0);
  assertNoNestedInteractive(tree);
  assert.doesNotMatch(renderToStaticMarkup(tree), /hidden-reader|Lectora|Mensaje visible/);
  assert.equal(nodes(tree).filter((node) => node.type === "button").at(-1).props.disabled, true);
});
