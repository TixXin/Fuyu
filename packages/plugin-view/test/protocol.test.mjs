import assert from "node:assert/strict";
import { test } from "node:test";
import {
  VIEW_BLOCK_TYPES,
  VIEW_LIMITS,
  VIEW_PROTOCOL_VERSION,
  VIEW_TONES,
  actionSafetyLevel,
  controlsBlock,
  createViewDocument,
  detailBlock,
  formBlock,
  gridBlock,
  isSafeViewUrl,
  listBlock,
  metricBlock,
  normalizeTone,
  normalizeViewIcon,
  resolveViewText,
  stackBlock,
  validateViewBlock,
  validateViewDocument,
  viewAction,
} from "../src/index.mjs";

test("protocol helpers normalize tones, icons, localized text and safety tiers", () => {
  assert.equal(VIEW_PROTOCOL_VERSION, "fuyu-view/v1");
  assert.deepEqual(VIEW_TONES, ["neutral", "accent", "success", "warning", "danger", "info"]);
  assert.deepEqual(VIEW_BLOCK_TYPES, ["metric", "list", "grid", "detail", "form", "controls", "stack"]);

  assert.equal(normalizeTone("default"), "neutral");
  assert.equal(normalizeTone("warning"), "warning");
  assert.equal(normalizeTone("unknown", "info"), "info");

  assert.equal(resolveViewText({ "zh-CN": "天气", en: "Weather" }, "zh-CN"), "天气");
  assert.equal(resolveViewText({ "zh-CN": "天气", en: "Weather" }, "en-US"), "Weather");
  assert.equal(resolveViewText({ en: "Only EN" }, "zh-CN"), "Only EN");
  assert.equal(resolveViewText("", "en", "Fallback"), "Fallback");

  assert.deepEqual(normalizeViewIcon("cloud-sun"), { name: "cloud-sun" });
  assert.deepEqual(normalizeViewIcon("emoji:🚀"), { emoji: "🚀" });
  assert.deepEqual(normalizeViewIcon({ image: "assets/star.png" }), { url: "assets/star.png" });
  assert.equal(normalizeViewIcon("   "), null);

  assert.equal(isSafeViewUrl("https://fuyu.tix.xin/docs"), true);
  assert.equal(isSafeViewUrl("javascript:alert(1)"), false);
  assert.equal(isSafeViewUrl("file:///etc/passwd"), false);
  assert.equal(isSafeViewUrl("data:image/svg+xml;base64,PHN2Zz4=", { allowDataImage: true }), false);
  assert.equal(isSafeViewUrl("data:image/png;base64,iVBORw0KGgo=", { allowDataImage: true }), true);
  assert.equal(isSafeViewUrl("../secret.png", { allowRelative: true }), false);
  assert.equal(isSafeViewUrl("assets/icon.png", { allowRelative: true }), true);

  assert.equal(actionSafetyLevel(viewAction({ id: "c", title: "Copy", dispatch: { kind: "copy", text: "hi" } })), "read");
  assert.equal(actionSafetyLevel(viewAction({ id: "w", title: "Run", dispatch: { kind: "command", command: "run" } })), "write");
  assert.equal(actionSafetyLevel(viewAction({ id: "d", title: "Delete", destructive: true, dispatch: { kind: "command", command: "del" } })), "control");
});

test("validateViewDocument accepts all 7 valid view primitives", () => {
  const sampleAction = viewAction({
    id: "open-doc",
    title: { "zh-CN": "打开", en: "Open" },
    tone: "default",
    primary: true,
    shortcut: "mod+o",
    confirm: { title: "确认打开？", confirmLabel: "继续" },
    dispatch: { kind: "openUrl", url: "https://fuyu.tix.xin" },
  });

  const blocks = [
    metricBlock({
      value: "24°C",
      label: { "zh-CN": "上海", en: "Shanghai" },
      caption: "多云转晴",
      icon: { name: "cloud-sun" },
      tone: "accent",
      trend: { direction: "up", label: "+2°C", tone: "warning" },
      progress: { value: 72, max: 100, kind: "ring" },
      staleAfterMs: 600_000,
      actions: [sampleAction],
    }),
    listBlock({
      searchBar: { placeholder: "搜索书签", filtering: "host" },
      sections: [
        {
          id: "recent",
          title: "最近",
          items: [
            {
              id: "b1",
              title: "Fuyu Docs",
              subtitle: "fuyu.tix.xin",
              icon: { url: "assets/star.png" },
              accessories: [{ text: "3 天前", tone: "info" }],
              detail: { markdown: "# Docs", metadata: [{ label: "Type", text: "Site" }, { separator: true }] },
              actions: [sampleAction],
            },
          ],
        },
      ],
    }),
    gridBlock({
      columns: 4,
      aspect: "16/9",
      items: [
        { id: "g1", title: "Sky", content: { color: "#38bdf8" } },
        { id: "g2", title: "Sun", content: { emoji: "☀️" } },
      ],
    }),
    detailBlock({
      markdown: "## Release Notes\nAll good.",
      metadata: [
        { label: "Link", link: { url: "https://github.com/TixXin/fuyu", text: "Repo" } },
        { label: "Tags", tags: [{ text: "stable", tone: "success" }] },
      ],
      actions: [viewAction({ id: "send", title: "Send", dispatch: { kind: "intent", payloadType: "text/markdown", data: "# Hi" } })],
    }),
    formBlock({
      fields: [
        { id: "name", type: "text", title: "名称", required: true },
        { id: "mode", type: "select", title: "模式", options: [{ value: "fast", title: "快速" }] },
        { id: "enabled", type: "checkbox", title: "启用" },
      ],
      submitLabel: "保存",
      submitAction: "save",
    }),
    controlsBlock({
      items: [
        { kind: "button", id: "play", label: "播放", action: viewAction({ id: "play", title: "播放", dispatch: { kind: "command", command: "media.play" } }) },
        { kind: "toggle", id: "mute", label: "静音", value: false, action: viewAction({ id: "mute", title: "静音", dispatch: { kind: "callback", action: "toggleMute" } }) },
        { kind: "slider", id: "vol", label: "音量", value: 60, min: 0, max: 100, step: 5, action: viewAction({ id: "vol", title: "音量", dispatch: { kind: "callback", action: "setVolume" } }) },
      ],
    }),
    stackBlock({
      direction: "horizontal",
      gap: "md",
      children: [
        metricBlock({ value: "3", label: "今日待办" }),
        controlsBlock({
          items: [
            { kind: "button", id: "add", label: "新增", action: viewAction({ id: "add", title: "新增", dispatch: { kind: "command", command: "todo.add" } }) },
          ],
        }),
      ],
    }),
  ];

  for (const block of blocks) {
    const doc = createViewDocument(block, { id: `sample-${block.type}`, title: `Sample ${block.type}` });
    const res = validateViewDocument(doc);
    assert.equal(res.ok, true, `${block.type} failed: ${JSON.stringify(res.errors)}`);
    assert.ok(res.stats.bytes > 0);
    assert.ok(res.stats.nodes >= 1);
  }
});

test("validateViewDocument rejects deep stack nesting, unsafe URLs, oversize markdown and node/byte limits", () => {
  const leaf = metricBlock({ value: "1", label: "Leaf" });
  const depth5 = stackBlock({
    direction: "vertical",
    children: [
      stackBlock({
        direction: "vertical",
        children: [
          stackBlock({
            direction: "vertical",
            children: [stackBlock({ direction: "vertical", children: [leaf] })],
          }),
        ],
      }),
    ],
  });
  const deepRes = validateViewBlock(depth5);
  assert.equal(deepRes.ok, false);
  assert.ok(deepRes.errors.some((e) => e.code === "max-depth"), JSON.stringify(deepRes.errors));

  const unsafeDoc = createViewDocument(
    detailBlock({
      markdown: "x".repeat(VIEW_LIMITS.markdown + 1),
      metadata: [{ label: "Bad", link: { url: "javascript:alert(1)" } }],
      actions: [
        {
          id: "xss",
          title: "Click",
          icon: { url: "data:image/svg+xml;base64,PHN2Zz4=" },
          dispatch: { kind: "openUrl", url: "javascript:void(0)" },
        },
      ],
    }),
  );
  const unsafeRes = validateViewDocument(unsafeDoc);
  assert.equal(unsafeRes.ok, false);
  assert.ok(unsafeRes.errors.some((e) => e.code === "too-long" && e.path === "block.markdown"));
  assert.ok(unsafeRes.errors.filter((e) => e.code === "unsafe-url").length >= 3, JSON.stringify(unsafeRes.errors));

  const manyItems = listBlock({
    items: Array.from({ length: 10 }, (_, i) => ({ id: `i${i}`, title: `Item ${i}` })),
  });
  const limitedNodes = validateViewBlock(manyItems, { limits: { maxNodes: 5 } });
  assert.equal(limitedNodes.ok, false);
  assert.ok(limitedNodes.errors.some((e) => e.code === "max-nodes"));

  const limitedBytes = validateViewBlock(manyItems, { limits: { bytes: 64 } });
  assert.equal(limitedBytes.ok, false);
  assert.ok(limitedBytes.errors.some((e) => e.code === "too-large"));

  const badProtocol = validateViewDocument({ protocol: "fuyu-view/v99", block: leaf });
  assert.equal(badProtocol.ok, false);
  assert.ok(badProtocol.errors.some((e) => e.code === "invalid-protocol"));
});
