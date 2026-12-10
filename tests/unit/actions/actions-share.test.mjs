import test from "node:test";
import assert from "node:assert/strict";
import { gunzipSync } from "node:zlib";
import { actionFileText, exportFileName, SHARE_LINK_LIMIT, SHARE_LINK_PREFIX, shareLinkOf } from "../../../src/desktop/ui/features/actions/share.ts";
import { importOfferOf, isActionFileName } from "../../../src/desktop/ui/features/actions/settings/importOffer.ts";

const DOC = {
  format: 1,
  id: "local/k3m9x2qa",
  title: { "zh-CN": "用 GitHub 搜", en: "Search GitHub" },
  accepts: { input: "text" },
  steps: [{ type: "openUrl", url: "https://github.com/search?q={{input|url}}" }],
};

const unpack = (link) => JSON.parse(gunzipSync(Buffer.from(link.slice(SHARE_LINK_PREFIX.length), "base64url")).toString("utf8"));

test("a share link is fuyu://action/import with base64url gzip JSON that the app can unpack, and only URL-safe characters", async () => {
  const link = await shareLinkOf(DOC);
  assert.ok(link.startsWith("fuyu://action/import?d="));
  assert.match(link.slice(SHARE_LINK_PREFIX.length), /^[A-Za-z0-9_-]+$/);
  assert.deepEqual(unpack(link), DOC);
});

test("an action too big for an 8 KB link gets no link instead of one the app would refuse", async () => {
  let seed = 7;
  const noise = Array.from({ length: 12000 }, () => {
    seed = (seed * 16807) % 2147483647;
    return String.fromCharCode(97 + (seed % 26));
  }).join("");
  assert.equal(await shareLinkOf({ ...DOC, description: noise }), null);
  const fits = await shareLinkOf({ ...DOC, description: "x".repeat(60000) });
  assert.ok(fits && fits.length <= SHARE_LINK_LIMIT, "text that packs well still fits");
});

test("exported files are .fuyuaction named after the title, and keep to names the app accepts and Windows can store", () => {
  const accepted = (name) => name.endsWith(".fuyuaction") && !/[\\/:*?"<>|\u0000-\u001f]/.test(name) && !name.startsWith(".") && !name.includes("..") && [...name].length <= 120;
  const cases = [
    ["用 GitHub 搜", "用 GitHub 搜.fuyuaction"],
    ['a/b:c*?"<>|d', "a b c d.fuyuaction"],
    ["..hidden..", "hidden.fuyuaction"],
    ["   ", "k3m9x2qa.fuyuaction"],
    ["...", "k3m9x2qa.fuyuaction"],
    ["line\nbreak", "line break.fuyuaction"],
  ];
  for (const [title, expected] of cases) {
    assert.equal(exportFileName(title, DOC.id), expected);
    assert.ok(accepted(expected), expected);
  }
  const long = exportFileName("长".repeat(200), DOC.id);
  assert.ok(accepted(long) && long.startsWith("长".repeat(60) + "."), long);
  assert.equal(exportFileName("", "@someone/shout"), "shout.fuyuaction");
  assert.deepEqual(JSON.parse(actionFileText(DOC)), DOC);
  assert.ok(actionFileText(DOC).endsWith("}\n"));
});

test("the import confirmation is built from the validator: what it does, whether it replaces one, and why a broken file is refused", () => {
  const existing = { id: DOC.id, doc: DOC, imported: null };
  const fromFile = importOfferOf({ kind: "file", fileName: "x.fuyu-action.json", text: `﻿${JSON.stringify(DOC)}` }, [existing]);
  assert.equal(fromFile.kind, "import");
  assert.equal(fromFile.from, "file");
  assert.equal(fromFile.fileName, "x.fuyu-action.json");
  assert.equal(fromFile.check.ok, true);
  assert.ok(fromFile.check.summary.sentences.some((sentence) => sentence["zh-CN"].includes("github.com")));
  assert.equal(fromFile.replaces, existing);

  const fromLink = importOfferOf({ kind: "link", text: JSON.stringify({ ...DOC, id: "local/zzzzzzzz" }) }, [existing]);
  assert.equal(fromLink.from, "link");
  assert.equal(fromLink.fileName, null);
  assert.equal(fromLink.replaces, null);

  const broken = importOfferOf({ kind: "file", fileName: "x.fuyu-action.json", text: JSON.stringify({ ...DOC, steps: [{ type: "openUrl", url: "ftp://x/{{input}}" }] }) }, []);
  assert.equal(broken.check.ok, false);
  assert.equal(broken.doc, null);
  assert.ok(broken.check.errors.length > 0);
  assert.equal(importOfferOf({ kind: "file", fileName: "a.json", text: "not json" }, []).check.ok, false);

  assert.deepEqual(importOfferOf({ kind: "install", id: "@someone/shout" }, []), { kind: "install", id: "@someone/shout" });
  assert.ok(isActionFileName("Search (2).FuyuAction"));
  assert.ok(isActionFileName("Search.Fuyu-Action (2).JSON"), "files exported before .fuyuaction still import");
  assert.ok(!isActionFileName("package.json"));
  assert.ok(!isActionFileName("a.fuyuaction.exe"));
});
