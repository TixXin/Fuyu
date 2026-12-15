import assert from "node:assert/strict";
import test from "node:test";
import { CLIP_LIMIT, clipErrorKey, imageLabel, isCaptured, isLink, isListChange, kindOf, pushedEntry, readAllowed, readClipboardMethods, readHistory, readPicture, sendable, shownEntries, withEntry } from "../../../src/mobile/src/core/clipboardSurface.ts";

const TEXT = { id: "t1", text: "meeting at 3", truncated: false, copiedAt: 10, favorite: false, kind: "text" };
const LINK = { id: "l1", text: "wss://relay.example.com/ws", truncated: false, copiedAt: 9, favorite: true, kind: "text" };
const PICTURE = { id: "p1", text: "", truncated: false, copiedAt: 8, favorite: false, kind: "image", image: { width: 1280, height: 720, bytes: 90_000 } };

test("the history keeps text and image entries and drops anything malformed", () => {
  const history = readHistory({ items: [TEXT, PICTURE, { id: "x" }, { text: "no id" }, { id: "y", kind: "image" }, null], hidden: 2 });
  assert.deepEqual(history, { items: [TEXT, PICTURE], hidden: 2 });
  assert.deepEqual(readHistory(null), { items: [], hidden: 0 });
  assert.deepEqual(readHistory({ items: [{ ...TEXT, kind: undefined }] }).items[0].kind, "text", "entries from an older computer are text");
});

test("the clipboard's grant comes from surfaces.list and a missing surface means an old computer", () => {
  const listed = { surfaces: [{ plugin: "@ann/quotes", surface: "quotes", allowed: { read: true } }, { plugin: "builtin:clipboard", surface: "clipboard", allowed: { read: true, write: true, control: false } }] };
  assert.deepEqual(readAllowed(listed), { read: true, write: true, control: false });
  assert.equal(readAllowed({ surfaces: [] }), null);
  assert.deepEqual(readAllowed({ surfaces: [{ plugin: "builtin:clipboard", surface: "clipboard" }] }), { read: false, write: false, control: false });
  assert.deepEqual(readClipboardMethods({ surfaces: [{ plugin: "builtin:clipboard", surface: "clipboard", methods: [{ name: "history", level: "read" }, { name: "imagePut", level: "write" }] }] }), ["history", "imagePut"]);
  assert.equal(readClipboardMethods({ surfaces: [] }), null);
  assert.equal(readHistory({ items: [], hidden: 0, maxImageBytes: 5_242_880 }).maxImageBytes, 5_242_880);
});

test("a pushed copy goes to the top once, newest first, and other events are told apart", () => {
  const event = { plugin: "builtin:clipboard", surface: "clipboard", event: "captured", data: { id: "n1", kind: "text", copiedAt: 20, bytes: 3, item: { ...TEXT, id: "n1", text: "new", copiedAt: 20 } } };
  const entry = pushedEntry(event);
  assert.equal(entry.id, "n1");
  assert.deepEqual(withEntry([TEXT, LINK], entry).map((item) => item.id), ["n1", "t1", "l1"]);
  assert.deepEqual(withEntry([entry, TEXT], { ...entry, favorite: true }).map((item) => item.id), ["n1", "t1"]);
  assert.equal(withEntry(Array.from({ length: CLIP_LIMIT }, (_, n) => ({ ...TEXT, id: `o${n}`, copiedAt: n })), entry).length, CLIP_LIMIT);
  assert.equal(pushedEntry({ ...event, data: { id: "n1" } }), null, "a push without the entry asks for the history again");
  assert.ok(isCaptured(event));
  assert.equal(pushedEntry({ ...event, plugin: "@ann/quotes" }), null);
  assert.ok(isListChange({ list: true }));
  assert.ok(!isListChange(event));
});

test("search and filters pick text, links and images", () => {
  const all = [TEXT, LINK, PICTURE];
  assert.deepEqual(kindOf(LINK), "links");
  assert.deepEqual(shownEntries(all, "all", "").map((item) => item.id), ["t1", "l1", "p1"]);
  assert.deepEqual(shownEntries(all, "text", "").map((item) => item.id), ["t1"]);
  assert.deepEqual(shownEntries(all, "links", "").map((item) => item.id), ["l1"]);
  assert.deepEqual(shownEntries(all, "images", "").map((item) => item.id), ["p1"]);
  assert.deepEqual(shownEntries(all, "all", " RELAY ").map((item) => item.id), ["l1"]);
  assert.ok(isLink("https://fuyu.app/x") && isLink("www.example.com") && !isLink("see https://x.y later"));
});

test("text to send is non-empty and within the gateway's limit, and errors map to copy", () => {
  assert.ok(sendable(" hi "));
  assert.ok(!sendable("   "));
  assert.ok(!sendable("x".repeat(32_769)));
  assert.equal(clipErrorKey("NOT_GRANTED"), "clipNotGranted");
  assert.equal(clipErrorKey("TOO_LARGE"), "clipTooLarge");
  assert.equal(clipErrorKey("NOT_FOUND"), "clipGone");
  assert.equal(clipErrorKey("BUSY"), "clipBusy");
  assert.equal(clipErrorKey("TIMEOUT"), "clipFailed");
  assert.equal(imageLabel(PICTURE.image), "1280×720");
  assert.equal(imageLabel(undefined), "");
});

test("an image answer needs its data", () => {
  assert.deepEqual(readPicture({ id: "p1", size: "original", mime: "image/png", width: 2, height: 1, bytes: 4, data: "iVBORw==" }), { id: "p1", size: "original", mime: "image/png", width: 2, height: 1, bytes: 4, data: "iVBORw==" });
  assert.equal(readPicture({ id: "p1", data: "" }), null);
  assert.equal(readPicture(null), null);
});
