import assert from "node:assert/strict";
import test from "node:test";
import {
  onyxCardActionText,
  onyxCardProgress,
  onyxCardState,
  onyxCardTokens,
  onyxCompactDuration,
  onyxDetailProgressText,
  onyxFooterCounts,
} from "../../../src/desktop/ui/features/agent-status/views/onyxSessionState.ts";
import { buildOverviewCards, quotaTone } from "../../../src/desktop/ui/features/agent-status/usageOverview.ts";

const LABELS = {
  fiveHour: "5h",
  weekly: "Weekly",
  monthly: "Monthly",
  gemini: "Gemini",
  thirdParty: "Claude/GPT",
  names: { month: "Monthly", cursorAuto: "Auto" },
};

test("onyxCardState separates thinking, working, waiting, completed, and failed", () => {
  assert.equal(onyxCardState({ phase: "running", currentTool: null }, "working"), "thinking");
  assert.equal(onyxCardState({ phase: "running", currentTool: { name: "Bash", detail: "pnpm test" } }, "working"), "working");
  assert.equal(onyxCardState({ phase: "waiting", currentTool: null }, "needs"), "waiting");
  assert.equal(onyxCardState({ phase: "completed", currentTool: null }, "yourTurn"), "waiting");
  assert.equal(onyxCardState({ phase: "stale", currentTool: null }, "stale"), "waiting");
  assert.equal(onyxCardState({ phase: "completed", currentTool: null }, "done"), "completed");
  assert.equal(onyxCardState({ phase: "failed", currentTool: null }, "failed"), "failed");
});

test("onyxCardProgress uses todos ratio when present and falls back to 35% unknown", () => {
  assert.deepEqual(onyxCardProgress({ todos: { done: 2, total: 5, current: "test" } }), { percent: 40, known: true });
  assert.deepEqual(onyxCardProgress({ todos: { done: 0, total: 10, current: "start" } }), { percent: 8, known: true });
  assert.deepEqual(onyxCardProgress({ todos: null }), { percent: 35, known: false });
  assert.deepEqual(onyxCardProgress({ todos: { done: 0, total: 0, current: null } }), { percent: 35, known: false });
});

test("onyxCardTokens formats compact token counts with uppercase K and M", () => {
  assert.equal(onyxCardTokens(null), null);
  assert.equal(onyxCardTokens(0), null);
  assert.equal(onyxCardTokens(850), "850");
  assert.equal(onyxCardTokens(18_400), "18.4K");
  assert.equal(onyxCardTokens(186_000), "186K");
  assert.equal(onyxCardTokens(1_800_000), "1.8M");
});

test("onyxCompactDuration formats active turns and falls back to age for inactive sessions", () => {
  const now = 10_000_000;
  assert.equal(onyxCompactDuration({ phase: "running", turnStartedAt: now - 25_000 }, now, "1m"), "<1m");
  assert.equal(onyxCompactDuration({ phase: "running", turnStartedAt: now - 140_000 }, now, "1m"), "2m");
  assert.equal(onyxCompactDuration({ phase: "running", turnStartedAt: now - 3_900_000 }, now, "1h"), "1h 5m");
  assert.equal(onyxCompactDuration({ phase: "completed", turnStartedAt: now - 90_000 }, now, "12m"), "12m");
});

test("onyxFooterCounts counts only non-zero states in display order", () => {
  const counts = onyxFooterCounts([
    { session: { phase: "completed", currentTool: null }, light: "done" },
    { session: { phase: "running", currentTool: null }, light: "working" },
    { session: { phase: "running", currentTool: { name: "Read", detail: "a.ts" } }, light: "working" },
    { session: { phase: "completed", currentTool: null }, light: "done" },
  ]);
  assert.deepEqual(counts, [
    { state: "thinking", count: 1 },
    { state: "working", count: 1 },
    { state: "completed", count: 2 },
  ]);
});

test("onyxCardActionText and onyxDetailProgressText prefer tool/message/todo/prompt in order", () => {
  const prompt = (text) => `You: ${text}`;
  assert.equal(
    onyxCardActionText({ currentTool: { name: "Bash", detail: "git status" }, lastMessage: "msg", lastPrompt: "p", todos: null }, true, prompt),
    "Bash git status",
  );
  assert.equal(
    onyxCardActionText({ currentTool: { name: "Bash", detail: "git status" }, lastMessage: "msg", lastPrompt: "p", todos: null }, false, prompt),
    "msg",
  );
  assert.equal(
    onyxDetailProgressText({ lastMessage: null, todos: { done: 1, total: 3, current: "Run checks" }, lastPrompt: "p" }, "Working"),
    "Run checks",
  );
});

test("quotaTone maps remaining quota thresholds >30% ok, <=30% warn, <=10% danger", () => {
  assert.equal(quotaTone(0), "ok");
  assert.equal(quotaTone(69), "ok");
  assert.equal(quotaTone(70), "warn");
  assert.equal(quotaTone(89), "warn");
  assert.equal(quotaTone(90), "danger");
  assert.equal(quotaTone(100), "danger");
});

test("buildOverviewCards maps single, concentric, dual model, balance, credits and skips empty providers", () => {
  const now = Date.now();
  const usages = {
    claude: {
      updatedAt: now - 60_000,
      plan: "Max",
      fiveHour: { name: "", used: 92, resetsAt: now + 3_600_000 },
      sevenDay: { name: "", used: 40, resetsAt: now + 4 * 86_400_000 },
      models: [],
    },
    codex: {
      updatedAt: now - 60_000,
      plan: "Plus",
      fiveHour: null,
      sevenDay: { name: "", used: 24, resetsAt: now + 3 * 86_400_000 },
      models: [],
    },
    others: {
      antigravity: {
        updatedAt: now - 60_000,
        plan: "Pro",
        fiveHour: { name: "", used: 42, resetsAt: now + 3_600_000 },
        sevenDay: { name: "", used: 18, resetsAt: now + 5 * 86_400_000 },
        models: [{ name: "3p5h", used: 36, resetsAt: now + 3_600_000 }],
      },
      cursor: {
        updatedAt: now - 60_000,
        plan: "Pro",
        fiveHour: null,
        sevenDay: null,
        models: [{ name: "month", used: 26, resetsAt: now + 10 * 86_400_000 }],
      },
      glm: {
        updatedAt: now - 60_000,
        plan: null,
        fiveHour: null,
        sevenDay: null,
        models: [],
      },
    },
    credits: {
      dsh: {
        provider: "dsh",
        updatedAt: now - 60_000,
        source: "dshApi",
        available: true,
        credits: null,
        wallets: [{ currency: "CNY", total: "68.40", toppedUp: "68.40", granted: "0.00" }],
        error: null,
      },
      workbuddy: {
        provider: "workbuddy",
        updatedAt: now - 60_000,
        source: "workbuddy",
        available: true,
        credits: { today: 120, sevenDay: 840, total: 2000, totalTokens: 0, sessions: 2 },
        wallets: [],
        error: null,
      },
    },
    readAt: now,
  };

  const remainingCards = buildOverviewCards(usages, { show: "remaining" }, LABELS);
  assert.deepEqual(
    remainingCards.map((card) => [card.source, card.kind]),
    [
      ["claudeCode", "concentric"],
      ["codex", "single"],
      ["antigravity", "dual"],
      ["cursor", "single"],
      ["workbuddy", "credits"],
      ["dsh", "balance"],
    ],
  );

  const claude = remainingCards[0];
  assert.equal(claude.kind, "concentric");
  assert.equal(claude.outer.label, "Weekly");
  assert.equal(claude.outer.display, 60);
  assert.equal(claude.outer.tone, "ok");
  assert.equal(claude.inner.label, "5h");
  assert.equal(claude.inner.display, 8);
  assert.equal(claude.inner.tone, "danger");
  assert.equal(claude.center.display, 8);

  const codex = remainingCards[1];
  assert.equal(codex.kind, "single");
  assert.equal(codex.ring.display, 76);
  assert.equal(codex.ring.label, "Weekly");

  const ag = remainingCards[2];
  assert.equal(ag.kind, "dual");
  assert.deepEqual(ag.rings.map((ring) => [ring.label, ring.display]), [["Gemini", 58], ["Claude/GPT", 64]]);

  const dsh = remainingCards[5];
  assert.equal(dsh.kind, "balance");
  assert.equal(dsh.total, "68.40");
  assert.equal(dsh.currency, "CNY");

  const usedCards = buildOverviewCards(usages, { show: "used", agentsOff: ["workbuddy"] }, LABELS);
  assert.equal(usedCards.some((card) => card.source === "workbuddy"), false);
  const usedCodex = usedCards.find((card) => card.source === "codex");
  assert.equal(usedCodex?.kind, "single");
  assert.equal(usedCodex.ring.display, 24);
  assert.equal(usedCodex.ring.tone, "ok");
});
