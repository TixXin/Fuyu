import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { checkView } from "../../../packages/plugin-base/src/host/command-view-check.mjs";
import { check, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { detailView, isProfileDir, listView, parseBookmarks, profileRoots, searchBookmarks, viewFor } from "../../../plugins/v3/official/bookmarks/src/model.ts";

const DIR = fileURLToPath(new URL("../../../plugins/v3/official/bookmarks", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-bookmarks-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const FILE = JSON.stringify({
  roots: {
    bookmark_bar: {
      type: "folder",
      name: "Bookmarks bar",
      children: [
        { type: "url", guid: "a", name: "Fuyu docs", url: "https://fuyu.tix.xin/docs", date_added: "13370000000000000" },
        { type: "folder", name: "Work", children: [{ type: "url", guid: "b", name: "Issue tracker", url: "https://github.com/TixXin/fuyu/issues" }] },
        { type: "url", guid: "c", name: "Local script", url: "javascript:alert(1)" },
      ],
    },
    other: { type: "folder", name: "Other", children: [{ type: "url", guid: "d", name: "", url: "https://www.example.com/x" }] },
  },
});

const bookmarks = parseBookmarks(FILE, { browser: "chrome", profile: "Default" });

test("bookmarks are read from Chromium files with their folders, skipping non-web links", () => {
  assert.deepEqual(bookmarks.map((item) => [item.title, item.folder]), [
    ["Fuyu docs", []],
    ["Issue tracker", ["Work"]],
    ["https://www.example.com/x", []],
  ]);
  assert.equal(new Date(bookmarks[0].addedAt).getUTCFullYear(), 2024);
  assert.deepEqual(parseBookmarks("{not json", { browser: "edge", profile: "Default" }), []);
  assert.ok(isProfileDir("Profile 3") && isProfileDir("Default") && !isProfileDir("System Profile"));
  assert.deepEqual(profileRoots("linux", "/home/a", undefined), []);
  assert.equal(profileRoots("win32", "C:\\Users\\a", "C:\\Users\\a\\AppData\\Local")[1].parts.at(-1), "User Data");
});

test("search ranks title matches first and needs every word", () => {
  assert.deepEqual(searchBookmarks(bookmarks, "issue").map((item) => item.title), ["Issue tracker"]);
  assert.deepEqual(searchBookmarks(bookmarks, "fuyu").map((item) => item.title), ["Fuyu docs", "Issue tracker"]);
  assert.deepEqual(searchBookmarks(bookmarks, "work tracker").map((item) => item.title), ["Issue tracker"]);
  assert.deepEqual(searchBookmarks(bookmarks, "nothing here"), []);
});

test("every view the plugin hands out passes the host's view check", () => {
  for (const locale of ["zh-CN", "en"]) {
    const list = checkView(listView(bookmarks, "", locale, 1));
    assert.equal(list.searchBar.filtering, "plugin");
    assert.equal(list.sections[0].items[0].actions.find((action) => action.primary).openUrl, "https://fuyu.tix.xin/docs");
    checkView(detailView(bookmarks[1], locale));
    checkView(listView([], "", locale, 0));
  }
  assert.equal(viewFor(bookmarks, { id: bookmarks[1].id }, "", "en", 1).type, "detail");
  assert.equal(viewFor(bookmarks, { query: "docs" }, "docs", "en", 1).sections[0].items.length, 1);
  assert.equal(listView([], "", "en", 0).emptyView.title, "No browser bookmarks found");
});

test("the plugin declares a fallback view command and passes the official check", async () => {
  const result = await check(DIR, { official: true });
  assert.deepEqual(result.errors, []);
  const packed = await pack(DIR, { official: true, outDir: join(scratch, "out"), packDir: join(scratch, "pack") });
  assert.deepEqual(packed.manifest.fuyu.commands.map((command) => [command.id, command.mode, command.fallback]), [["search", "view", true]]);
});
