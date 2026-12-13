import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { commandsV1 } from "@fuyu/plugin-base/services";
import { intentsDef } from "../src/app/intents.mjs";
import { NON_REPLACEABLE_SERVICES } from "../src/host/builtins.mjs";
import { workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

function manifest(name, repo, app) {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${repo}`,
    engines: { fuyu: ">=0.3.18-beta.1" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试插件", en: "Test plugin" },
      icon: "icon.svg",
      categories: ["utilities"],
      host: "host.mjs",
      ...app,
    },
  });
}

const OCR_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.register("ocr", (args) => {
    return {
      markdown: "# Extracted from " + args.payload.path,
      grant: args.payload.grant,
      files: args.files,
    };
  });
  ctx.commands.view("gallery", () => ({
    type: "list",
    sections: [{
      items: [{
        id: "img-1",
        title: "Sample",
        payload: { type: "text/markdown", text: "# Hello" },
        actions: [
          { id: "jump-notes", title: "Open in Notes", primary: true },
          { id: "jump-missing", title: "Jump missing" },
          { id: "jump-run", title: "Jump run cmd" },
          { id: "handoff-view", title: "Handoff to view" },
          { id: "handoff-pick", title: "Handoff pick" },
        ],
      }],
    }],
  }));
  ctx.commands.onAction("gallery", ({ action }) => {
    if (action === "jump-notes") return { push: { plugin: "@bob/notes", command: "preview", args: { from: "ocr" } } };
    if (action === "jump-missing") return { push: { plugin: "@nobody/missing", command: "x" } };
    if (action === "jump-run") return { push: { plugin: "@bob/notes", command: "save" } };
    if (action === "handoff-view") return { handoff: { payload: { type: "text/markdown", text: "# Handed off" }, target: { plugin: "@bob/notes", command: "preview" } } };
    if (action === "handoff-pick") return { handoff: { payload: { type: "text/markdown", text: "# Pick target" } } };
    return {};
  });
}
`;

const NOTES_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  const saved = [];
  ctx.commands.register("save", (args) => {
    saved.push(args.payload);
    return { count: saved.length, text: args.payload.text, type: args.payload.type };
  });
  ctx.commands.view("preview", ({ args }) => ({
    type: "detail",
    markdown: args?.payload?.text ?? args?.from ?? "empty",
  }));
}
`;

const ARCHIVE_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.register("bundle", (args) => ({ type: args.payload.type, paths: args.payload.paths }));
  ctx.commands.register("plain", (args) => ({ echoed: args.payload.text }));
}
`;

async function openIntentWorkspace() {
  const made = workspace({
    "data/plugins.yml": [
      '- id: "@alice/ocr"',
      "  source: market",
      '- id: "@bob/notes"',
      "  source: market",
      '- id: "@carol/archive"',
      "  source: market",
      "",
    ].join("\n"),
    "data/packages/@alice/ocr/package.json": manifest("@alice/ocr", "alice/ocr", {
      inject: { required: ["commands"] },
      activation: ["command:ocr", "command:gallery"],
      commands: [
        { id: "ocr", title: { "zh-CN": "图片文字识别", en: "OCR Image" }, accepts: ["image"], produces: ["text/markdown"], keywords: ["scan"] },
        { id: "gallery", title: { "zh-CN": "图片库", en: "Gallery" }, mode: "view" },
      ],
    }),
    "data/packages/@alice/ocr/icon.svg": "<svg/>",
    "data/packages/@alice/ocr/host.mjs": OCR_HOST,
    "data/packages/@bob/notes/package.json": manifest("@bob/notes", "bob/notes", {
      inject: { required: ["commands"] },
      activation: ["command:save", "command:preview"],
      commands: [
        { id: "save", title: { "zh-CN": "存为笔记", en: "Save Note" }, accepts: ["text/markdown"], produces: ["json/note"] },
        { id: "preview", title: { "zh-CN": "预览笔记", en: "Preview Note" }, mode: "view", accepts: ["text/markdown"] },
      ],
    }),
    "data/packages/@bob/notes/icon.svg": "<svg/>",
    "data/packages/@bob/notes/host.mjs": NOTES_HOST,
    "data/packages/@carol/archive/package.json": manifest("@carol/archive", "carol/archive", {
      inject: { required: ["commands"] },
      activation: ["command:bundle", "command:plain"],
      commands: [
        { id: "bundle", title: { "zh-CN": "打包文件", en: "Bundle Files" }, accepts: ["files"] },
        { id: "plain", title: { "zh-CN": "纯文本处理", en: "Plain Text" }, accepts: ["text/plain"] },
      ],
    }),
    "data/packages/@carol/archive/icon.svg": "<svg/>",
    "data/packages/@carol/archive/host.mjs": ARCHIVE_HOST,
  });
  cleanup.push(made.remove);
  const sampleImage = join(made.dir, "sample.png");
  writeFileSync(sampleImage, "png-bytes");
  const host = await startHost({ dir: join(made.dir, "data") });
  cleanup.push(() => host.stop());
  await host.settle();
  const intents = host.ctx.services.get(intentsDef);
  const commands = host.ctx.services.get(commandsV1);
  return { host, made, sampleImage, intents, commands };
}

test("intents/v1 discovers dormant plugins without requires, wakes them on dispatch, and chains payloads", async () => {
  const { host, sampleImage, intents } = await openIntentWorkspace();

  assert.ok(NON_REPLACEABLE_SERVICES.includes("intents/v1"));

  const types = await intents.types();
  assert.deepEqual(types.types, ["text/plain", "text/markdown", "url", "file", "files", "image", "json"]);
  assert.ok(types.maxInlineBytes > 0);

  assert.equal(host.status().find((item) => item.id === "@alice/ocr").state, "dormant");
  assert.equal(host.status().find((item) => item.id === "@bob/notes").state, "dormant");

  const imageTargets = (await intents.find({ accepts: "image" })).targets;
  assert.equal(imageTargets.length, 1);
  assert.equal(imageTargets[0].plugin, "@alice/ocr");
  assert.equal(imageTargets[0].command, "ocr");
  assert.equal(imageTargets[0].dormant, true);
  assert.deepEqual(imageTargets[0].produces, ["text/markdown"]);

  const mdTargets = (await intents.find({ accepts: "text/markdown" })).targets;
  assert.deepEqual(
    mdTargets.map((item) => `${item.plugin}:${item.command}`),
    ["@bob/notes:preview", "@bob/notes:save", "@carol/archive:plain"],
  );

  const filtered = (await intents.find({ accepts: "text/markdown", query: "预览" })).targets;
  assert.deepEqual(filtered.map((item) => item.command), ["preview"]);

  const ocrRes = await intents.dispatch({
    plugin: "@alice/ocr",
    command: "ocr",
    payload: { type: "image", path: sampleImage, mime: "image/png" },
  });
  assert.equal(ocrRes.ok, true);
  assert.equal(ocrRes.mode, "run");
  assert.match(ocrRes.output.markdown, /# Extracted from /);
  assert.deepEqual(ocrRes.output.grant, { access: "read-only", singleUse: true });
  assert.equal(host.status().find((item) => item.id === "@alice/ocr").state, "running");

  const noteRes = await intents.dispatch({
    plugin: "@bob/notes",
    command: "save",
    payload: { type: "text/markdown", text: ocrRes.output.markdown },
  });
  assert.equal(noteRes.ok, true);
  assert.equal(noteRes.mode, "run");
  assert.equal(noteRes.output.count, 1);
  assert.equal(noteRes.output.text, ocrRes.output.markdown);
  assert.equal(host.status().find((item) => item.id === "@bob/notes").state, "running");

  const viewRes = await intents.dispatch({
    plugin: "@bob/notes",
    command: "preview",
    payload: { type: "text/markdown", text: "# View Doc" },
  });
  assert.equal(viewRes.ok, true);
  assert.equal(viewRes.mode, "view");
  assert.deepEqual(viewRes.open, {
    plugin: "@bob/notes",
    command: "preview",
    args: { payload: { type: "text/markdown", text: "# View Doc" } },
  });

  const fileAsFiles = await intents.dispatch({
    plugin: "@carol/archive",
    command: "bundle",
    payload: { type: "file", path: sampleImage },
  });
  assert.equal(fileAsFiles.ok, true);
  assert.equal(fileAsFiles.output.type, "files");
  assert.equal(fileAsFiles.output.paths.length, 1);
});

test("intents/v1 enforces payload compatibility, inline size cap, and path safety", async () => {
  const { made, intents } = await openIntentWorkspace();

  await assert.rejects(
    () => intents.dispatch({ plugin: "@alice/ocr", command: "ocr", payload: { type: "text/plain", text: "nope" } }),
    (error) => error.code === "incompatible-payload",
  );

  await assert.rejects(
    () => intents.dispatch({ plugin: "@bob/notes", command: "save", payload: { type: "text/markdown", text: "x".repeat(300 * 1024) } }),
    (error) => error.code === "payload-too-large",
  );

  await assert.rejects(
    () => intents.dispatch({ plugin: "@alice/ocr", command: "ocr", payload: { type: "image", path: join(made.dir, "missing.png") } }),
    (error) => error.code === "bad-path",
  );

  await assert.rejects(
    () => intents.dispatch({ plugin: "@alice/ocr", command: "ocr", payload: { type: "image", path: made.dir } }),
    (error) => error.code === "bad-path",
  );

  if (process.platform !== "win32") {
    await assert.rejects(
      () => intents.dispatch({ plugin: "@alice/ocr", command: "ocr", payload: { type: "image", path: "/etc/hosts" } }),
      (error) => error.code === "forbidden-path",
    );
  }
});

test("command-view supports cross-plugin push and handoff with target validation", async () => {
  const { commands } = await openIntentWorkspace();
  const opened = await commands.view({ plugin: "@alice/ocr", command: "gallery", locale: "en" });
  assert.equal(opened.view.type, "list");
  assert.deepEqual(opened.view.sections[0].items[0].payload, { type: "text/markdown", text: "# Hello" });

  const pushed = await commands.action({
    plugin: "@alice/ocr",
    command: "gallery",
    viewId: opened.viewId,
    action: "jump-notes",
    item: { id: "img-1", section: null },
  });
  assert.deepEqual(pushed.push, { plugin: "@bob/notes", command: "preview", args: { from: "ocr" } });

  await assert.rejects(
    () =>
      commands.action({
        plugin: "@alice/ocr",
        command: "gallery",
        viewId: opened.viewId,
        action: "jump-missing",
        item: { id: "img-1", section: null },
      }),
    (error) => error.code === "not-found",
  );

  await assert.rejects(
    () =>
      commands.action({
        plugin: "@alice/ocr",
        command: "gallery",
        viewId: opened.viewId,
        action: "jump-run",
        item: { id: "img-1", section: null },
      }),
    (error) => error.code === "not-view",
  );

  const handoffView = await commands.action({
    plugin: "@alice/ocr",
    command: "gallery",
    viewId: opened.viewId,
    action: "handoff-view",
    item: { id: "img-1", section: null },
  });
  assert.deepEqual(handoffView.push, {
    plugin: "@bob/notes",
    command: "preview",
    args: { payload: { type: "text/markdown", text: "# Handed off" } },
  });
  assert.equal(handoffView.handoff, undefined);

  const handoffPick = await commands.action({
    plugin: "@alice/ocr",
    command: "gallery",
    viewId: opened.viewId,
    action: "handoff-pick",
    item: { id: "img-1", section: null },
  });
  assert.deepEqual(handoffPick.handoff, { payload: { type: "text/markdown", text: "# Pick target" } });
});
