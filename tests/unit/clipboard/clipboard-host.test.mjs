import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { RUST_METHODS, clipboardV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { MAX_IMAGE_BYTES, MAX_LIMIT, capturedOf, copyParamsOf, fromRust, imageParamsOf, limitOf, pasteParamsOf, serviceTexts } from "../../../src/desktop/ui/features/clipboard/host/index.mjs";
import { clearClipboardActionsForTest, createClipboardActionRegistry, getClipboardActionsForItem, registerClipboardAction, resolveClipboardActionLabel } from "../../../src/desktop/ui/features/clipboard/host/actions.mjs";
import { MAX_WIRE_FILES, wireItemOf } from "../../../src/desktop/ui/features/clipboard/host/actionService.mjs";
import { filterActions, withPluginClipboardActions } from "../../../src/desktop/ui/features/clipboard/popupActions.ts";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(methods) {
  assert.deepEqual(Object.keys(methods).filter((method) => !RUST_METHODS.includes(method)), [], "the fake answers only methods Rust registers");
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return {
    rpc,
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    send: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

async function open(methods) {
  const dir = mkdtempSync(join(tmpdir(), "clipboard-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const rust = fakeRust(methods);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let clipboard;
  const fork = host.ctx.plugin({ name: "asker", apply: (ctx) => void (clipboard = ctx.services.get(clipboardV1)) });
  await host.settle();
  const entries = [...host.ctx.loader.entries(), { fork, options: { id: "asker", [Symbol.for("fuyu.plugin-source")]: { source: "builtin" } } }];
  host.ctx.loader.entries = () => entries;
  return { host, rust, clipboard };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (check()) return true;
    await sleep(10);
  }
  return check();
}

const NOTE = { id: "c-1", text: "meeting at 3", truncated: false, copiedAt: 10, favorite: true, masked: false, kind: "text" };
const PICTURE = { id: "p-1", text: "", truncated: false, copiedAt: 11, favorite: false, masked: false, kind: "image", image: { width: 800, height: 600, bytes: 90_000 } };

test("the clipboard plugin provides clipboard/v1 and reads the history through Rust", async () => {
  const { host, rust, clipboard } = await open({
    "clipboard.history": ({ limit }) => ({ items: limit === 1 ? [NOTE] : [NOTE, { ...NOTE, id: "c-2", favorite: false }] }),
  });
  assert.equal(host.status().find((plugin) => plugin.id === "clipboard").state, "running");
  assert.deepEqual(await clipboard.history({ limit: 1 }), { items: [NOTE] });
  assert.equal((await clipboard.history({})).items.length, 2);
  assert.deepEqual(rust.asked("clipboard.history"), [{ limit: 1 }, { limit: null }]);
  await assert.rejects(clipboard.history({ limit: 0 }), { code: "bad-params" });
  await assert.rejects(clipboard.history({ limit: MAX_LIMIT + 1 }), { code: "bad-params" });
  await assert.rejects(clipboard.history({ limit: 2, images: "yes" }), { code: "bad-params" });
  await assert.rejects(clipboard.history({ limit: 2, kinds: ["image"] }), { code: "bad-params" });
  assert.equal(rust.asked("clipboard.history").length, 2);
});

test("clipboard/v1 lists images only when asked and hands out a thumbnail or the original within maxBytes", async () => {
  const { rust, clipboard } = await open({
    "clipboard.history": ({ images }) => ({ items: images ? [PICTURE, NOTE] : [NOTE] }),
    "clipboard.image": ({ id, size, maxBytes }) => {
      if (id !== "p-1") throw Object.assign(new Error("That clipboard image is gone."), { code: "not-found" });
      if (size === "original" && maxBytes < 90_000) throw Object.assign(new Error("over the limit"), { code: "too-large" });
      return { id, size, mime: "image/png", width: size === "thumb" ? 128 : 800, height: size === "thumb" ? 96 : 600, bytes: 4, data: "iVBORw==", extra: 1 };
    },
  });
  assert.deepEqual(await clipboard.history({}), { items: [NOTE] });
  assert.deepEqual(await clipboard.history({ images: true }), { items: [PICTURE, NOTE] });
  assert.deepEqual(rust.asked("clipboard.history"), [{ limit: null }, { limit: null, images: true }]);
  assert.deepEqual(await clipboard.image({ id: "p-1" }), { id: "p-1", size: "thumb", mime: "image/png", width: 128, height: 96, bytes: 4, data: "iVBORw==" });
  await assert.rejects(clipboard.image({ id: "p-1", size: "original", maxBytes: 5000 }), { code: "too-large" });
  await assert.rejects(clipboard.image({ id: "gone" }), { code: "not-found" });
  await assert.rejects(clipboard.image({ id: "p-1", size: "huge" }), { code: "bad-params" });
  assert.deepEqual(rust.asked("clipboard.image")[0], { id: "p-1", size: "thumb", maxBytes: MAX_IMAGE_BYTES });
  assert.deepEqual(imageParamsOf({ id: "p-1", size: "original", maxBytes: 1024 }), { id: "p-1", size: "original", maxBytes: 1024 });
  assert.throws(() => imageParamsOf({ id: "p-1", maxBytes: MAX_IMAGE_BYTES + 1 }), { code: "bad-params" });
  assert.throws(() => imageParamsOf({ id: "" }), { code: "bad-params" });
});

test("a switched-off clipboard in Rust is peer-gone, and a stopped clipboard plugin is not-ready", async () => {
  const { host, clipboard } = await open({
    "clipboard.history": () => {
      throw Object.assign(new Error("The clipboard plugin is switched off."), { code: "inactive" });
    },
  });
  await assert.rejects(clipboard.history({}), (error) => error.code === "peer-gone" && error.data.reason === "inactive");
  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "clipboard").update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "clipboard/v1")));
  await assert.rejects(clipboard.history({}), { code: "not-ready" });
});

test("the window's answer and the host's answer turn into the same shape", () => {
  assert.deepEqual(serviceTexts({ items: [{ ...NOTE, extra: true }, { text: "no id" }] }), { items: [NOTE] });
  assert.deepEqual(serviceTexts(null), { items: [] });
  assert.equal(limitOf({}), undefined);
  assert.equal(limitOf(null), undefined);
  assert.equal(limitOf({ limit: 5 }), 5);
  assert.throws(() => limitOf({ limit: 1.5 }), { code: "bad-params" });
  assert.throws(() => limitOf({ limit: "5" }), { code: "bad-params" });
  assert.deepEqual(copyParamsOf({ text: "hello" }), { text: "hello" });
  assert.throws(() => copyParamsOf({ text: "  " }), { code: "bad-params" });
  assert.throws(() => copyParamsOf({ text: "hi", extra: 1 }), { code: "bad-params" });
  assert.deepEqual(pasteParamsOf({ text: "hello" }), { text: "hello", enter: false });
  assert.deepEqual(pasteParamsOf({ text: "hello", enter: true }), { text: "hello", enter: true });
  assert.throws(() => pasteParamsOf({ text: "" }), { code: "bad-params" });
  assert.throws(() => pasteParamsOf({ text: "hi", enter: "yes" }), { code: "bad-params" });
  assert.equal(fromRust({ code: "bad-params", message: "no" }).code, "bad-params");
  assert.equal(fromRust("plain").data.reason, "failed");
});

test("clipboard/v1 supports copyText and pasteText, and plugins can register clipboard actions that clean up on stop", async () => {
  const { host, rust, clipboard } = await open({
    "clipboard.history": () => ({ items: [NOTE] }),
    "clipboard.copyText": () => ({ ok: true }),
    "clipboard.pasteText": () => ({ ok: true }),
  });
  assert.deepEqual(await clipboard.copyText({ text: "copied" }), { ok: true });
  assert.deepEqual(await clipboard.pasteText({ text: "pasted", enter: true }), { ok: true });
  assert.deepEqual(rust.asked("clipboard.copyText"), [{ text: "copied" }]);
  assert.deepEqual(rust.asked("clipboard.pasteText"), [{ text: "pasted", enter: true }]);

  let ranWith = null;
  let actionsApi;
  const sub = host.ctx.plugin({
    name: "url-opener",
    inject: ["clipboard.actions"],
    apply(ctx) {
      actionsApi = ctx.clipboardActions;
      ctx.clipboardActions.register({
        id: "uppercase-paste",
        label: { zh: "转为大写粘贴", en: "Paste Uppercase" },
        keywords: ["upper", "caps"],
        group: "paste",
        match: (item) => item.kind === "text" && !item.masked,
        run: (context) => {
          ranWith = context.item.text?.toUpperCase() ?? "";
        },
      });
    },
  });
  await host.settle();
  const matched = actionsApi.forItem({ id: "1", kind: "text", text: "abc", preview: "abc", hash: "h", createdAt: 1, copiedAt: 1 });
  assert.equal(matched.length, 1);
  assert.equal(resolveClipboardActionLabel(matched[0].label, "en"), "Paste Uppercase");
  assert.deepEqual(matched[0].keywords, ["upper", "caps"]);
  assert.equal(
    actionsApi.forItem({ id: "2", kind: "image", preview: "img", hash: "h2", createdAt: 1, copiedAt: 1 }).length,
    0,
  );
  await actionsApi.run("uppercase-paste", {
    item: { id: "1", kind: "text", text: "abc", preview: "abc", hash: "h", createdAt: 1, copiedAt: 1 },
    locale: "zh",
  });
  assert.equal(ranWith, "ABC");
  sub.dispose();
  await host.settle();
  assert.equal(actionsApi.list().length, 0);

  clearClipboardActionsForTest();
  let windowPasted = "";
  const off = registerClipboardAction({
    id: "window-action",
    label: { zh: "窗口动作", en: "Window Action" },
    keywords: ["slug", "kebab"],
    group: "paste",
    match: (item) => item.kind === "text",
    run: (context) => {
      windowPasted = `${context.item.text}-kebab`;
    },
  });
  const textEntry = { id: "1", kind: "text", text: "hi", preview: "hi", hash: "h", createdAt: 1, copiedAt: 1 };
  assert.equal(getClipboardActionsForItem(textEntry).length, 1);
  const merged = withPluginClipboardActions(
    [
      { id: "paste", group: "paste", label: "Paste", icon: "paste" },
      { id: "delete", group: "entry", label: "Delete", icon: "trash" },
    ],
    textEntry,
    "en",
  );
  assert.deepEqual(merged.map((action) => action.id), ["paste", "plugin:window-action", "delete"]);
  assert.deepEqual(filterActions(merged, "kebab").map((action) => action.id), ["plugin:window-action"]);
  merged[1].run();
  await sleep(5);
  assert.equal(windowPasted, "hi-kebab");
  off();
  assert.equal(getClipboardActionsForItem(textEntry).length, 0);
});

test("a new copy reaches clipboard/v1 listeners as what was copied, never the content", async () => {
  const { host, rust } = await open({});
  const heard = [];
  await host.ctx.plugin({ name: "listener", apply: (ctx) => void ctx.services.get(clipboardV1).on("captured", (event) => heard.push(event)) });
  rust.send("clipboard.captured", { id: "c-9", kind: "image", copiedAt: 5, bytes: 2048, files: 0, masked: false, source: "Preview", text: "leak" });
  rust.send("clipboard.captured", { id: 3, kind: "text" });
  assert.ok(await until(() => heard.length === 1));
  await sleep(20);
  assert.deepEqual(heard, [{ id: "c-9", kind: "image", copiedAt: 5, bytes: 2048, files: 0, masked: false, source: "Preview" }]);
  assert.deepEqual(capturedOf({ id: "a", kind: "files", files: 2, bytes: -1 }), { id: "a", kind: "files", copiedAt: 0, bytes: 0, files: 2, masked: false });
  assert.equal(capturedOf({ id: "a", kind: "html" }), null);
  assert.equal(capturedOf(null), null);
});

test("clipboard actions match text by default and images or files only when they ask for them", () => {
  const registry = createClipboardActionRegistry();
  const image = { id: "i", kind: "image", preview: "img", path: "/tmp/a.png", hash: "h", createdAt: 1, copiedAt: 1 };
  const files = { id: "f", kind: "files", preview: "a.txt", files: ["/tmp/a.txt"], hash: "h", createdAt: 1, copiedAt: 1 };
  const text = { id: "t", kind: "text", text: "hi", preview: "hi", hash: "h", createdAt: 1, copiedAt: 1 };
  registry.register({ id: "plain", label: { zh: "Plain", en: "Plain" }, run: () => {} });
  registry.register({ id: "ocr", label: { zh: "OCR", en: "OCR" }, kinds: ["image"], run: () => {} });
  registry.register({ id: "zip", label: { zh: "Zip", en: "Zip" }, kinds: ["files", "image"], match: (item) => item.kind === "files", run: () => {} });
  const ids = (item) => registry.forItem(item).map((spec) => spec.id);
  assert.deepEqual(ids(text), ["plain"]);
  assert.deepEqual(ids(image), ["ocr"]);
  assert.deepEqual(ids(files), ["zip"]);
  assert.throws(() => registry.register({ id: "bad", label: { zh: "Bad", en: "Bad" }, kinds: ["html"], run: () => {} }), { code: "bad-params" });
  assert.throws(() => registry.register({ id: "empty", label: { zh: "Empty", en: "Empty" }, kinds: [], run: () => {} }), { code: "bad-params" });
  const many = Array.from({ length: MAX_WIRE_FILES + 5 }, (_, index) => `/tmp/${index}.txt`);
  const wired = wireItemOf({ item: { id: "f", kind: "files", preview: "x", files: [...many, 3, ""] } }, "forItem");
  assert.equal(wired.files.length, MAX_WIRE_FILES);
  assert.equal(wireItemOf({ item: { id: "i", kind: "image", path: "/tmp/a.png" } }, "forItem").path, "/tmp/a.png");
  assert.equal("path" in wireItemOf({ item: { id: "i", kind: "image", path: "" } }, "forItem"), false);
});

test("clipboard/v1 gates includeRich by clipboard:rich permission, masks secrets, and watches changed on interest", async () => {
  const SOURCE = Symbol.for("fuyu.plugin-source");
  const TIER = Symbol.for("fuyu.plugin-tier");
  const { host, rust } = await open({
    "clipboard.history": ({ includeRich }) => ({
      items: includeRich
        ? [
            { id: "f-1", text: "a.txt", truncated: false, copiedAt: 30, favorite: false, masked: false, kind: "files", files: ["/tmp/a.txt"], sourceApp: "Finder", pinned: false },
            { id: "h-1", text: "hi", truncated: false, copiedAt: 20, favorite: true, masked: false, kind: "text", html: "<b>hi</b>", note: "memo", sourceApp: "Notes", pinned: true },
            { id: "m-1", text: "****", truncated: false, copiedAt: 10, favorite: false, masked: true, kind: "text", html: "<p>secret</p>", note: "pw", files: ["/secret"] },
          ]
        : [NOTE],
    }),
    "clipboard.watch": ({ enabled }) => ({ watching: enabled }),
    "systemControl.grantStatus": ({ pluginId }) => ({ clipboardRead: pluginId === "@demo/rich" }),
  });

  const mount = async (id, opts) => {
    let client;
    const fork = host.ctx.plugin({
      name: id,
      apply: (ctx) => void (client = ctx.services.get(clipboardV1)),
    });
    await host.settle();
    const baseEntries = [...host.ctx.loader.entries()];
    baseEntries.push({ fork, options: { id, ...opts } });
    host.ctx.loader.entries = () => baseEntries;
    return client;
  };
  const richCaller = await mount("@demo/rich", { [SOURCE]: { source: "market", declared: { permissions: ["clipboard:read", "clipboard:rich"] } } });
  const plainCaller = await mount("@demo/plain", { [SOURCE]: { source: "market", declared: { permissions: ["clipboard:read"] } } });
  const restrictedCaller = await mount("@demo/restricted", { [TIER]: "restricted", [SOURCE]: { source: "manual", declared: { permissions: ["clipboard:rich"] } } });

  const richResult = await richCaller.history({ includeRich: true });
  assert.equal(richResult.items[0].kind, "files");
  assert.deepEqual(richResult.items[0].files, ["/tmp/a.txt"]);
  assert.equal(richResult.items[1].html, "<b>hi</b>");
  assert.equal(richResult.items[1].note, "memo");
  assert.equal(richResult.items[1].sourceApp, "Notes");
  assert.equal(richResult.items[1].pinned, true);
  assert.equal(richResult.items[2].masked, true);
  assert.equal("html" in richResult.items[2], false);
  assert.equal("note" in richResult.items[2], false);
  assert.equal("files" in richResult.items[2], false);

  await assert.rejects(plainCaller.history({ includeRich: true }), { code: "forbidden", data: { permission: "clipboard:read" } });
  await assert.rejects(restrictedCaller.history({ includeRich: true }), { code: "forbidden" });
  await assert.rejects(richCaller.history({ includeRich: "yes" }), { code: "bad-params" });

  const seen = [];
  const off = plainCaller.on("changed", (event) => seen.push(event));
  assert.ok(await until(() => rust.asked("clipboard.watch").some((item) => item?.enabled === true)));
  rust.send("clipboard.changed", { at: 1234, count: 3, latestId: "f-1" });
  assert.ok(await until(() => seen.length === 1));
  assert.deepEqual(seen[0], { at: 1234, count: 3, latestId: "f-1" });
  off();
  assert.ok(await until(() => rust.asked("clipboard.watch").some((item) => item?.enabled === false)));
});
