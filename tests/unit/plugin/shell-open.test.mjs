import assert from "node:assert/strict";
import test from "node:test";
import { callArgs, collectHandlers, extensionOf, fileNameOf, offerTitle, offersFor, registeredExtensions } from "../../../src/desktop/ui/features/updater/shell-open/fileHandlers.ts";
import { buildContentDropActions } from "../../../src/desktop/ui/features/updater/shell-open/contentDrop.ts";
import { contentDropNotice, failedNotice, noHandlerNotice, pickNotice, SHELF_ACTION_ID, unreadableNotice } from "../../../src/desktop/ui/features/updater/shell-open/notices.ts";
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

test("directory and wildcard handlers match folders without polluting registry extensions", () => {
  const dirItems = [
    item("@ann/dir", "inspect", [handler("inspect", ["directory"], true)]),
    item("@bob/all", "any", [handler("any", ["*"], true)]),
    item("@cat/png", "img", [handler("img", ["png"], true)]),
  ];
  const entries = collectHandlers(dirItems);
  assert.deepEqual(registeredExtensions(entries), ["png"]);

  const dirs = new Set(["/work/my-repo"]);
  const offers = offersFor(entries, ["/work/my-repo", "/work/pic.png"], { directories: dirs });
  assert.deepEqual(
    offers.map((offer) => [offer.entry.handlerId, offer.calls]),
    [
      ["inspect", [["/work/my-repo"]]],
      ["any", [["/work/my-repo", "/work/pic.png"]]],
      ["img", [["/work/pic.png"]]],
    ],
  );
  assert.deepEqual(callArgs(["/work/my-repo"], "drop", ["/work/my-repo"]), {
    files: ["/work/my-repo"],
    source: "drop",
    directories: ["/work/my-repo"],
  });
  assert.equal(fileNameOf("/work/my-repo/"), "my-repo");
});

test("drop pick notice includes the file shelf option when enabled and respects the button cap", () => {
  const many = Array.from({ length: 7 }, (_, at) => item(`@p/p${at}`, "run", [handler(`h${at}`, ["png"])]));
  const entries = collectHandlers(many);
  const plan = planBatch(entries, { files: ["/a/1.png"], source: "drop", rejected: 0, canSaveToShelf: true });
  assert.equal(plan.kind, "pick");
  assert.equal(plan.canSaveToShelf, true);

  const text = {
    pickTitle: (count) => `pick ${count}`,
    pickBody: (name, count) => `${name}/${count}`,
    saveToShelf: "Save to File Shelf",
    noHandlerTitle: "none",
    noHandlerBody: (count) => `none ${count}`,
    unreadableTitle: "unreadable",
    unreadableBody: "body",
    failedTitle: (name) => `failed ${name}`,
    failedBody: (reason) => reason,
    dropTextTitle: "Text",
    dropUrlTitle: "Link",
    dropImageTitle: "Image",
    dropOpenTextActions: "Text actions",
    dropOpenAsk: "Ask",
  };
  const notice = pickNotice(plan.offers, plan.files, text, "en", { includeShelf: true });
  assert.equal(notice.actions.length, 6);
  assert.deepEqual(notice.actions.at(-1), { id: SHELF_ACTION_ID, title: "Save to File Shelf" });
});

test("html content drops assemble matching plugin commands, text actions, and built-in fallbacks", () => {
  const commands = [
    {
      pluginId: "@ann/reader",
      id: "save-url",
      active: true,
      title: { "zh-CN": "收藏链接", en: "Save link" },
      accepts: ["url"],
    },
    {
      pluginId: "@bob/img",
      id: "upload",
      active: true,
      title: { "zh-CN": "传图床", en: "Upload image" },
      accepts: ["image"],
    },
    {
      pluginId: "@cat/off",
      id: "skip",
      active: false,
      title: { "zh-CN": "关闭", en: "Disabled" },
      accepts: ["*"],
    },
  ];
  const copy = { dropOpenTextActions: "Text actions", dropOpenAsk: "Quick Ask" };

  const urlPayload = { kind: "url", url: "https://fuyu.tix.xin", title: "Fuyu" };
  const urlActions = buildContentDropActions(urlPayload, {
    commands,
    pluginTextActions: [{ id: "translate", label: "Translate", note: null, icon: "languages" }],
    copy,
    locale: "en",
  });
  assert.deepEqual(
    urlActions.map((action) => action.kind),
    ["plugin-command", "text-action", "open-text-actions", "open-ask"],
  );
  assert.equal(urlActions[0].title, "Save link");
  assert.deepEqual(urlActions[0].args, {
    source: "drop",
    kind: "url",
    url: "https://fuyu.tix.xin",
    text: "https://fuyu.tix.xin",
    title: "Fuyu",
  });

  const imgPayload = { kind: "image", url: "https://example.com/a.png", name: "a.png", mime: "image/png" };
  const imgActions = buildContentDropActions(imgPayload, {
    commands,
    pluginTextActions: [],
    copy,
    locale: "zh-CN",
  });
  assert.equal(imgActions[0].kind, "plugin-command");
  assert.equal(imgActions[0].title, "传图床");

  const notice = contentDropNotice(urlPayload, urlActions, {
    menuLabel: "Handle",
    pickTitle: () => "",
    pickBody: () => "",
    saveToShelf: "Shelf",
    noHandlerTitle: "",
    noHandlerBody: () => "",
    unreadableTitle: "",
    unreadableBody: "",
    failedTitle: () => "",
    failedBody: () => "",
    dropTextTitle: "Text dropped",
    dropUrlTitle: "Link dropped",
    dropImageTitle: "Image dropped",
    dropOpenTextActions: "Text actions",
    dropOpenAsk: "Quick Ask",
  });
  assert.equal(notice.title, "Link dropped");
  assert.match(notice.body, /Fuyu/);
  assert.equal(notice.actions.length, 4);
});
