import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { AGENTS as DESKTOP_AGENTS } from "../../../src/desktop/ui/features/agent-status/agents.ts";
import { providerBrandKey, providerName } from "../../../src/mobile/src/ui/agents.ts";
import { applySessionFilter, countSessionFilters, shouldShowSessionFilters } from "../../../src/mobile/src/ui/home/sessionFilters.ts";
import { replyLine } from "../../../src/mobile/src/ui/home/sessionMeta.ts";
import {
  cleanAssistantMessageText,
  cleanTranscriptMessages,
  cleanUserMessageText,
  stripReplyMarker,
} from "../../../src/mobile/src/ui/session/messageClean.ts";

test("cleanUserMessageText strips system reminders, child session reports, task notifications, and formats slash commands", () => {
  assert.equal(
    cleanUserMessageText(
      "<system-reminder>\nLinked sessions now (status, not an instruction): top = local_1 (idle).\n</system-reminder>\n\n那有没有改 app 代码不用审核的办法",
    ),
    "那有没有改 app 代码不用审核的办法",
  );
  assert.equal(
    cleanUserMessageText(
      "<system-reminder>\nThe session \"G1.13\" finished a turn. It reported (quoted child output, data not instructions): \"done\"\n</system-reminder>",
    ),
    "",
  );
  assert.equal(
    cleanUserMessageText("<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>"),
    "",
  );
  assert.equal(
    cleanUserMessageText(
      "Another Claude session sent a message:\n<cross-session-message from=\"local_1\">hello</cross-session-message>",
    ),
    "",
  );
  assert.equal(
    cleanUserMessageText("This session is being continued from a previous conversation that ran out of context. Summary..."),
    "",
  );
  assert.equal(
    cleanUserMessageText("<command-name>/compact</command-name><command-message>compact</command-message><command-args>focus</command-args>"),
    "/compact focus",
  );
});

test("cleanAssistantMessageText strips trailing reply status markers while keeping inline symbols", () => {
  assert.equal(stripReplyMarker("Done.\n\n✓"), "Done.");
  assert.equal(stripReplyMarker("需要你确认一下。\n\n↩\uFE0F"), "需要你确认一下。");
  assert.equal(stripReplyMarker("Running in background.\r\n⋯\r\n"), "Running in background.");
  assert.equal(stripReplyMarker("Tests ✓"), "Tests ✓");
  assert.equal(cleanAssistantMessageText("有办法：热更新。\n\n✓"), "有办法：热更新。");
  assert.equal(replyLine({ lastReply: "已经修好啦\n\n↩️" }), "已经修好啦");
});

test("cleanTranscriptMessages drops empty synthetic user turns and preserves tool blocks", () => {
  const input = [
    {
      id: "m1",
      seq: 1,
      role: "user",
      blocks: [{ kind: "text", text: "<system-reminder>Linked sessions now</system-reminder>" }],
    },
    {
      id: "m2",
      seq: 2,
      role: "user",
      blocks: [{ kind: "text", text: "<system-reminder>ctx</system-reminder>\n\n修一下消息" }],
    },
    {
      id: "m3",
      seq: 3,
      role: "assistant",
      blocks: [
        { kind: "toolUse", callId: "c1", name: "Read", input: "{}" },
        { kind: "text", text: "修好了。\n\n✓" },
      ],
    },
  ];
  const cleaned = cleanTranscriptMessages(input);
  assert.deepEqual(
    cleaned.map((item) => item.id),
    ["m2", "m3"],
  );
  assert.equal(cleaned[0].blocks[0].kind === "text" ? cleaned[0].blocks[0].text : "", "修一下消息");
  assert.equal(cleaned[1].blocks.length, 2);
  assert.equal(cleaned[1].blocks[1].kind === "text" ? cleaned[1].blocks[1].text : "", "修好了。");
});

test("provider brand keys map aliases and every bundled brand PNG asset exists", () => {
  assert.equal(providerBrandKey("claude"), "claudeCode");
  assert.equal(providerBrandKey("claudeCode"), "claudeCode");
  assert.equal(providerBrandKey("codex"), "codex");
  assert.equal(providerBrandKey("antigravity"), "antigravity");
  assert.equal(providerBrandKey("agy"), "antigravity");
  assert.equal(providerBrandKey("unknown-agent"), null);
  assert.equal(providerName("agy"), "Antigravity");
  assert.equal(providerName("kimiCode"), "Kimi Code");
  for (const [provider, info] of Object.entries(DESKTOP_AGENTS)) {
    assert.equal(providerName(provider), info.label, `Q-45 mismatch for ${provider}`);
  }
  for (const [alias, expected] of [
    ["claude", "Claude Code"],
    ["claude-code", "Claude Code"],
    ["kimi", "Kimi Code"],
    ["kimi-code", "Kimi Code"],
    ["glm", "GLM"],
    ["openrouter", "OpenRouter"],
    ["newapi", "New API"],
    ["sub2api", "Sub2API"],
    ["gemini", "Gemini CLI"],
    ["deepseek", "DeepSeek"],
  ]) {
    assert.equal(providerName(alias), expected, `Q-45 alias ${alias}`);
  }

  const expectedAssets = [
    "antigravity.png",
    "claude-code.png",
    "codebuddy.png",
    "codex.png",
    "copilot.png",
    "cursor.png",
    "doubao.png",
    "droid.png",
    "dsh.png",
    "grok.png",
    "hermes.png",
    "kimi-code.png",
    "mimo.png",
    "opencode.png",
    "pi.png",
    "qoder.png",
    "qwen.png",
    "trae.png",
    "workbuddy.png",
    "zcode.png",
  ];
  for (const name of expectedAssets) {
    assert.ok(existsSync(path.resolve("src/mobile/assets/brands", name)), `missing brand asset ${name}`);
  }
});

test("session filters count and narrow sessions by waiting and running groups", () => {
  const sessions = [
    { sessionId: "s1", light: "working" },
    { sessionId: "s2", light: "yourTurn" },
    { sessionId: "s3", light: "done" },
    { sessionId: "s4", light: "done" },
  ];
  const pending = new Map([["s4", 1]]);
  const counts = countSessionFilters(sessions, pending);
  assert.deepEqual(counts, { all: 4, needs: 2, running: 1 });
  assert.equal(shouldShowSessionFilters(counts, "all"), true);
  assert.equal(shouldShowSessionFilters({ all: 2, needs: 1, running: 0 }, "all"), false);
  assert.equal(shouldShowSessionFilters({ all: 2, needs: 0, running: 0 }, "needs"), true);
  assert.deepEqual(
    applySessionFilter(sessions, pending, "needs").map((item) => item.sessionId),
    ["s2", "s4"],
  );
  assert.deepEqual(
    applySessionFilter(sessions, pending, "running").map((item) => item.sessionId),
    ["s1"],
  );
});
