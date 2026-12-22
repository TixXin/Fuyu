import assert from "node:assert/strict";
import { test } from "node:test";
import { checkView } from "../../../packages/plugin-base/src/host/command-view-check.mjs";
import { listView, parseBookmarks } from "../../../plugins/v3/official/bookmarks/src/model.ts";
import { normalizeConfig } from "../../../plugins/v3/official/image-host/src/model.ts";
import { errorInfo, putObject } from "../../../plugins/v3/official/image-host/src/upload.ts";

const bookmarkFile = (children) => JSON.stringify({ roots: { bookmark_bar: { type: "folder", name: "Bar", children } } });
const read = (children) => parseBookmarks(bookmarkFile(children), { browser: "edge", profile: "Default" });

test("bookmarks: a malformed address does not take the whole list down", () => {
  const bookmarks = read([
    { type: "url", guid: "a", name: "Good", url: "https://example.com/" },
    { type: "url", guid: "b", name: "Broken", url: "https://" },
    { type: "url", guid: "c", name: "Broken port", url: "http://example.com:99999/" },
  ]);
  const view = checkView(listView(bookmarks, "", "en", 1));
  assert.deepEqual(view.sections.flatMap((section) => section.items.map((item) => item.title)), ["Good"]);
});

test("bookmarks: extremely long addresses are left out and the rest still show", () => {
  const long = Array.from({ length: 4 }, (_, i) => ({ type: "url", guid: `l${i}`, name: `Long ${i}`, url: `https://example.com/?q=${"x".repeat(150_000)}` }));
  const bookmarks = read([...long, { type: "url", guid: "s", name: "Short", url: "https://example.com/" }]);
  const view = checkView(listView(bookmarks, "", "en", 1));
  assert.ok(view.sections[0].items.some((item) => item.title === "Short"));
});

const NOON = new Date(2026, 11, 17, 12).getTime();
const DAY = 86_400_000;
const session = (updatedAt) => ({ key: `claudeCode:${updatedAt}`, provider: "claudeCode", sessionId: String(updatedAt), title: "T", cwd: "app", phase: "done", light: "green", updatedAt, remoteHost: null });

const config = normalizeConfig({ endpoint: "https://s3.example.com", bucket: "shots", region: "auto" });
const put = (response, keys = { accessKeyId: "AK", secretAccessKey: "SK" }) =>
  putObject(async () => response, { config, keys, key: "a.png", body: new Uint8Array([1]), now: new Date(NOON) }).then(() => null, errorInfo);
