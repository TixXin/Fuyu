import assert from "node:assert/strict";
import { test } from "node:test";
import { createDemoClient } from "../../../src/mobile/src/core/demo/demoClient.ts";
import {
  addQuickReply,
  createQuickRepliesStore,
  defaultQuickReplies,
  insertQuickReplyAtSelection,
  moveQuickReply,
  normalizeQuickReplyText,
  parseStoredQuickReplies,
  QUICK_REPLY_MAX_COUNT,
  QUICK_REPLY_MAX_LENGTH,
  removeQuickReply,
  resolveQuickReplies,
  updateQuickReply,
} from "../../../src/mobile/src/core/quickReplies.ts";
import {
  applySlashCommand,
  detectSlashQuery,
  filterSlashCommands,
  normalizeSlashCommands,
  slashCommandDescription,
  slashMenuMaxHeight,
  supportsSlashCommands,
} from "../../../src/mobile/src/core/slashCommands.ts";
import { createHandlers as createFakeHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";

function makeMemoryBackend(initial = null) {
  let content = initial;
  let writes = 0;
  let removes = 0;
  return {
    backend: {
      async read() {
        return content;
      },
      async write(next) {
        writes += 1;
        content = next;
      },
      async remove() {
        removes += 1;
        content = null;
      },
    },
    getContent: () => content,
    getWrites: () => writes,
    getRemoves: () => removes,
  };
}

test("default quick replies provide localized zh and en items and follow language until customized", () => {
  const zhDefaults = defaultQuickReplies("zh");
  const enDefaults = defaultQuickReplies("en");
  assert.deepEqual(
    zhDefaults.map((item) => item.text),
    ["继续", "重试", "解释一下你的思路", "先停下等我确认"],
  );
  assert.deepEqual(
    enDefaults.map((item) => item.text),
    ["Continue", "Retry", "Explain your reasoning", "Pause and wait for my confirmation"],
  );
  assert.deepEqual(resolveQuickReplies(null, "zh"), zhDefaults);
  assert.deepEqual(resolveQuickReplies(null, "en"), enDefaults);

  const custom = [{ id: "c-1", text: "跑一下测试" }];
  assert.deepEqual(resolveQuickReplies(custom, "en"), custom);
});

test("quick reply mutations validate input, preserve order, and support add/edit/delete/reorder", () => {
  let list = defaultQuickReplies("zh");
  let seq = 1;
  const makeId = () => `id-${seq++}`;

  assert.deepEqual(addQuickReply(list, "   \n\t ", makeId), { ok: false, reason: "empty" });
  assert.deepEqual(addQuickReply(list, "x".repeat(QUICK_REPLY_MAX_LENGTH + 1), makeId), { ok: false, reason: "too-long" });

  const added = addQuickReply(list, "  跑一下\n单元测试\u0007 ", makeId);
  assert.equal(added.ok, true);
  list = added.items;
  assert.equal(list.at(-1)?.text, "跑一下 单元测试");

  const edited = updateQuickReply(list, "id-1", "只跑改到的测试");
  assert.equal(edited.ok, true);
  list = edited.items;
  assert.equal(list.at(-1)?.text, "只跑改到的测试");
  assert.deepEqual(updateQuickReply(list, "missing", "ok"), { ok: false, reason: "not-found" });

  const movedUp = moveQuickReply(list, "id-1", "up");
  assert.equal(movedUp[3].id, "id-1");
  assert.equal(movedUp[4].id, "default-pause");
  const movedDown = moveQuickReply(movedUp, "id-1", "down");
  assert.equal(movedDown[4].id, "id-1");
  assert.deepEqual(
    moveQuickReply(movedDown, "default-continue", "up").map((item) => item.id),
    movedDown.map((item) => item.id),
  );

  const removed = removeQuickReply(movedDown, "id-1");
  assert.equal(removed.length, 4);
  assert.equal(removed.some((item) => item.id === "id-1"), false);

  const full = Array.from({ length: QUICK_REPLY_MAX_COUNT }, (_, idx) => ({ id: `k-${idx}`, text: `item ${idx}` }));
  assert.deepEqual(addQuickReply(full, "one more", makeId), { ok: false, reason: "limit" });
});

test("quick reply cursor insertion places text at selection with clean spacing", () => {
  assert.deepEqual(insertQuickReplyAtSelection("", null, "继续"), { text: "继续", cursor: 2 });
  assert.deepEqual(insertQuickReplyAtSelection("请先检查", { start: 2, end: 2 }, "继续"), {
    text: "请先继续检查",
    cursor: 4,
  });
  assert.deepEqual(insertQuickReplyAtSelection("please check", { start: 6, end: 6 }, "Continue"), {
    text: "please Continue check",
    cursor: 15,
  });
  assert.deepEqual(insertQuickReplyAtSelection("old text here", { start: 0, end: 8 }, "Retry"), {
    text: "Retry here",
    cursor: 5,
  });
  assert.equal(normalizeQuickReplyText("line1\r\nline2\t\u0000"), "line1 line2");
});

test("quick replies store persists across reloads, handles corrupt data, and isolates demo mode", async () => {
  const mem = makeMemoryBackend();
  let demo = false;
  const demoListeners = new Set();
  const store = createQuickRepliesStore({
    backend: mem.backend,
    isDemo: () => demo,
    onDemoChange: (listener) => {
      demoListeners.add(listener);
      return () => demoListeners.delete(listener);
    },
  });

  await store.load();
  assert.equal(store.snapshot().loaded, true);
  assert.equal(store.snapshot().custom, null);

  await store.save([{ id: "u-1", text: "继续并跑测试" }]);
  assert.equal(mem.getWrites(), 1);
  assert.deepEqual(store.snapshot().custom, [{ id: "u-1", text: "继续并跑测试" }]);

  const reopened = createQuickRepliesStore({ backend: mem.backend, isDemo: () => false });
  await reopened.load();
  assert.deepEqual(reopened.snapshot().custom, [{ id: "u-1", text: "继续并跑测试" }]);

  demo = true;
  for (const listener of demoListeners) listener(true);
  assert.equal(store.snapshot().custom, null);
  await store.save([{ id: "d-1", text: "Demo only" }]);
  assert.equal(mem.getWrites(), 1);
  assert.deepEqual(store.snapshot().custom, [{ id: "d-1", text: "Demo only" }]);

  demo = false;
  for (const listener of demoListeners) listener(false);
  assert.deepEqual(store.snapshot().custom, [{ id: "u-1", text: "继续并跑测试" }]);

  await store.reset();
  assert.equal(mem.getRemoves(), 1);
  assert.equal(store.snapshot().custom, null);

  const corrupt = createQuickRepliesStore({ backend: makeMemoryBackend("{bad").backend, isDemo: () => false });
  await corrupt.load();
  assert.equal(corrupt.snapshot().custom, null);
  assert.equal(parseStoredQuickReplies("not-an-array"), null);
});

test("slash command detection, filtering, normalization, and insertion behave accurately", () => {
  assert.equal(supportsSlashCommands({ methods: ["desktop.about", "control.slashCommands"] }), true);
  assert.equal(supportsSlashCommands({ methods: ["desktop.about", "control.sendPrompt"] }), false);
  assert.equal(supportsSlashCommands(null), false);

  const normalized = normalizeSlashCommands({
    commands: [
      { name: "/compact", description: "Compact\u202e\ncontext", descriptions: { "zh-CN": "压缩上下文", en: "Compact context" }, source: "builtin" },
      { name: "/compact", description: "Duplicate ignored", source: "user" },
      { name: "bad-no-slash", description: "drop" },
      { name: "/bad space", description: "drop" },
      { name: "/test-changed", description: "Run changed tests", source: "project" },
    ],
  });
  assert.equal(normalized.length, 2);
  assert.equal(slashCommandDescription(normalized[0], "zh"), "压缩上下文");
  assert.equal(slashCommandDescription(normalized[0], "en"), "Compact context");
  assert.equal(slashCommandDescription(normalized[1], "zh"), "Run changed tests");

  assert.deepEqual(detectSlashQuery("/", { start: 1, end: 1 }), { query: "", start: 0, end: 1 });
  assert.deepEqual(detectSlashQuery("/co", { start: 3, end: 3 }), { query: "co", start: 0, end: 3 });
  assert.deepEqual(detectSlashQuery("/git:c", null), { query: "git:c", start: 0, end: 6 });
  assert.equal(detectSlashQuery("/compact now", { start: 12, end: 12 }), null);
  assert.equal(detectSlashQuery("check src/app.ts", { start: 16, end: 16 }), null);
  assert.equal(detectSlashQuery("", null), null);
  assert.equal(detectSlashQuery("/co", { start: 0, end: 3 }), null);

  const cmds = [
    { name: "/review", description: "Review changes", descriptions: { "zh-CN": "审查改动", en: "Review changes" }, source: "builtin" },
    { name: "/compact", description: "Compress history", descriptions: { "zh-CN": "压缩历史", en: "Compress history" }, source: "builtin" },
    { name: "/my-compact", description: "Custom helper", source: "project" },
  ];
  assert.deepEqual(
    filterSlashCommands(cmds, "comp", "zh").map((item) => item.name),
    ["/compact", "/my-compact"],
  );
  assert.deepEqual(
    filterSlashCommands(cmds, "审查", "zh").map((item) => item.name),
    ["/review"],
  );

  assert.deepEqual(applySlashCommand("/co", { query: "co", start: 0, end: 3 }, "/compact"), {
    text: "/compact ",
    cursor: 9,
  });
  assert.deepEqual(applySlashCommand("/co focus", { query: "co", start: 0, end: 3 }, "/compact"), {
    text: "/compact focus",
    cursor: 8,
  });

  const seHeight = slashMenuMaxHeight(667);
  assert.ok(seHeight >= 120 && seHeight <= 180);
});

test("demo client and fake desktop expose slash commands for Claude Code and hide them on old desktop or other agents", async () => {
  const demo = createDemoClient({ lang: "zh" });
  const demoAbout = await demo.request("desktop.about");
  assert.equal(supportsSlashCommands(demoAbout), true);
  const demoClaude = await demo.request("control.slashCommands", { provider: "claudeCode", sessionId: "demo-1" });
  assert.ok(demoClaude.commands.length >= 6);
  const demoCodex = await demo.request("control.slashCommands", { provider: "codex", sessionId: "demo-2" });
  assert.deepEqual(demoCodex.commands, []);
  demo.close();

  const noopEvents = { appended: () => undefined, closed: () => undefined, todos: () => undefined };
  const normalState = createState("normal", "Fake Mac");
  const normal = createFakeHandlers(normalState, noopEvents);
  const normalAbout = await normal["desktop.about"]({}, {});
  assert.equal(supportsSlashCommands(normalAbout), true);
  const claudeList = await normal["control.slashCommands"]({ provider: "claudeCode", sessionId: "s-need" }, {});
  assert.ok(claudeList.commands.some((item) => item.name === "/compact"));
  assert.ok(claudeList.commands.some((item) => item.source === "project"));
  const codexList = await normal["control.slashCommands"]({ provider: "codex", sessionId: "s-ask" }, {});
  assert.deepEqual(codexList.commands, []);

  normalState.slashMode = "empty";
  assert.deepEqual((await normal["control.slashCommands"]({ provider: "claudeCode", sessionId: "s-need" }, {})).commands, []);
  normalState.slashMode = "many";
  assert.ok((await normal["control.slashCommands"]({ provider: "claudeCode", sessionId: "s-need" }, {})).commands.length >= 20);

  const old = createFakeHandlers(createState("old", "Old Mac"), noopEvents);
  const oldAbout = await old["desktop.about"]({}, {});
  assert.equal(supportsSlashCommands(oldAbout), false);
  await assert.rejects(() => old["control.slashCommands"]({ provider: "claudeCode", sessionId: "s-need" }, {}), {
    code: "UNKNOWN_METHOD",
  });
});
