import assert from "node:assert/strict";
import test from "node:test";
import { callArgs, collectHandlers, extensionOf, fileNameOf, offerTitle, offersFor, registeredExtensions } from "../../../src/desktop/ui/features/updater/shell-open/fileHandlers.ts";
import { failedNotice, noHandlerNotice, pickNotice, unreadableNotice } from "../../../src/desktop/ui/features/updater/shell-open/notices.ts";
import { planBatch } from "../../../src/desktop/ui/features/updater/shell-open/plan.ts";
import { normalizeShellIntegration } from "../../../src/desktop/ui/features/updater/shell-open/storage.ts";

const handler = (id, extensions, multiple = false) => ({ id, title: { "zh-CN": `处理 ${id}`, en: `Handle ${id}` }, extensions, multiple });
const item = (pluginId, id, fileHandlers, active = true) => ({ pluginId, id, active, fileHandlers });
const items = [
  item("@ann/img", "compress", [handler("compress", ["png", "JPG"], true)]),
  item("@bob/zip", "pack", [handler("pack", ["png", "txt"])]),
  item("@cat/off", "x", [handler("x", ["png"])], false),
  { pluginId: "@dan/none", id: "y", active: true },
];

test("only active commands that declare handlers are collected, with lowercase extensions", () => {
  const entries = collectHandlers(items);
  assert.deepEqual(entries.map((entry) => `${entry.pluginId}:${entry.handlerId}`), ["@ann/img:compress", "@bob/zip:pack"]);
  assert.deepEqual(entries[0].extensions, ["png", "jpg"]);
  assert.deepEqual(registeredExtensions(entries), ["jpg", "png", "txt"]);
  assert.deepEqual(registeredExtensions([]), []);
});

test("extensions and names come from the last path part, on both separators", () => {
  assert.equal(extensionOf("C:\\Users\\me\\Photo.PNG"), "png");
  assert.equal(extensionOf("/home/me/archive.tar.gz"), "gz");
  assert.equal(extensionOf("/home/me/.hidden"), "");
  assert.equal(extensionOf("/home/me/no-extension"), "");
  assert.equal(extensionOf("/dir.with.dots/file"), "");
  assert.equal(fileNameOf("C:\\a\\b.png"), "b.png");
  assert.equal(fileNameOf("/a/b.png"), "b.png");
});

test("a handler that takes several files gets one call, one that does not gets one call per file", () => {
  const entries = collectHandlers(items);
  const offers = offersFor(entries, ["/a/1.png", "/a/2.jpg", "/a/3.txt", "/a/4.exe"]);
  const compress = offers.find((offer) => offer.entry.handlerId === "compress");
  const pack = offers.find((offer) => offer.entry.handlerId === "pack");
  assert.deepEqual(compress.calls, [["/a/1.png", "/a/2.jpg"]]);
  assert.deepEqual(pack.calls, [["/a/1.png"], ["/a/3.txt"]]);
  assert.deepEqual(offersFor(entries, ["/a/readme.md"]), []);
  assert.equal(offerTitle(compress, "en"), "Handle compress");
  assert.equal(offerTitle(compress, "zh-CN"), "处理 compress");
  assert.deepEqual(callArgs(["/a"], "drop"), { files: ["/a"], source: "drop" });
});

test("at most 200 files are offered to a handler", () => {
  const entries = collectHandlers(items);
  const many = Array.from({ length: 250 }, (_, at) => `/a/${at}.png`);
  const [compress] = offersFor(entries, many);
  assert.equal(compress.calls[0].length, 200);
});

test("files from the system run at once when one handler matches, and ask when several do", () => {
  const entries = collectHandlers(items);
  assert.equal(planBatch(entries, { files: ["/a/1.txt"], source: "open-with", rejected: 0 }).kind, "run");
  assert.equal(planBatch(entries, { files: ["/a/1.png"], source: "context-menu", rejected: 0 }).kind, "pick");
  assert.equal(planBatch(entries, { files: ["/a/1.png"], source: "drop", rejected: 0 }).kind, "pick");
  assert.equal(planBatch(entries, { files: ["/a/1.txt"], source: "drop", rejected: 0 }).kind, "pick");
  assert.deepEqual(planBatch(entries, { files: ["/a/1.md", "/a/2.md"], source: "open-with", rejected: 0 }), { kind: "none", count: 2 });
  assert.deepEqual(planBatch(entries, { files: [], source: "open-with", rejected: 3 }), { kind: "unreadable" });
});

test("the choice notice names the file and lists one button per handler", () => {
  const entries = collectHandlers(items);
  const offers = offersFor(entries, ["/a/1.png", "/a/2.png"]);
  const text = {
    pickTitle: (count) => `pick ${count}`,
    pickBody: (name, count) => `${name}/${count}`,
    noHandlerTitle: "none",
    noHandlerBody: (count) => `none ${count}`,
    unreadableTitle: "unreadable",
    unreadableBody: "body",
    failedTitle: (name) => `failed ${name}`,
    failedBody: (reason) => reason,
  };
  const notice = pickNotice(offers, ["/a/1.png", "/a/2.png"], text, "en");
  assert.equal(notice.title, "pick 2");
  assert.equal(notice.body, "1.png/2");
  assert.deepEqual(notice.actions.map((action) => action.title), ["Handle compress", "Handle pack"]);
  assert.deepEqual(notice.actions.map((action) => action.id), offers.map((offer) => offer.key));
  assert.equal(noHandlerNotice(3, text).body, "none 3");
  assert.equal(unreadableNotice(text).title, "unreadable");
  assert.equal(failedNotice("Pack", "boom", text).body, "boom");
  assert.deepEqual(noHandlerNotice(1, text).actions, []);
});

test("the switch is off unless it was stored as true", () => {
  assert.deepEqual(normalizeShellIntegration(undefined), { enabled: false });
  assert.deepEqual(normalizeShellIntegration("yes"), { enabled: false });
  assert.deepEqual(normalizeShellIntegration({ enabled: "true" }), { enabled: false });
  assert.deepEqual(normalizeShellIntegration({ enabled: true }), { enabled: true });
});
