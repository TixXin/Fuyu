import assert from "node:assert/strict";
import test from "node:test";
import "../island/islandPageSlot.mjs";
import {
  countActiveSessions,
  filterSessions,
  sessionAge,
  modelLabel,
  sameAgentSessions,
  sessionProject,
} from "../../../src/desktop/ui/features/agent-status/sessionList.ts";
import { resolveIslandPage } from "../../../src/desktop/ui/windows/island/features.ts";
import { shownEffort } from "../../../src/desktop/ui/features/agent-status/effortLabels.ts";

const session = (overrides = {}) => ({
  provider: "claudeCode",
  sessionId: "s1",
  cwd: "E:\\Projects\\fuyu",
  title: "设置界面完善思路",
  model: "Opus 5.5",
  effort: "medium",
  phase: "running",
  lastMessage: "先看一下现有代码。",
  updatedAt: 1_800_000_000_000,
  ...overrides,
});

test("running, waiting and stale sessions count as active", () => {
  const sessions = [
    session(),
    session({ sessionId: "s2", phase: "stale" }),
    session({ sessionId: "s3", phase: "completed" }),
    session({ sessionId: "s4", phase: "failed" }),
    session({ sessionId: "s5", phase: "waiting" }),
  ];
  assert.equal(countActiveSessions(sessions), 3);
  assert.equal(countActiveSessions([]), 0);
});

test("a poll with nothing new shown keeps the same list", () => {
  const list = [session()];
  assert.equal(sameAgentSessions(list, [session({ updatedAt: list[0].updatedAt + 5_000 })]), true);
  assert.equal(sameAgentSessions(list, [session({ phase: "completed" })]), false);
  assert.equal(sameAgentSessions(list, [session({ lastMessage: "做完了" })]), false);
  assert.equal(sameAgentSessions(list, [session({ updatedAt: list[0].updatedAt + 61_000 })]), false);
  assert.equal(sameAgentSessions(list, []), false);
});

test("labels for the session rows", () => {
  assert.equal(sessionProject("E:\\Projects\\fuyu\\"), "fuyu");
  assert.equal(sessionProject("/home/me/repo"), "repo");
  assert.equal(sessionProject(null), null);
  assert.equal(sessionProject("E:\\Projects\\fuyu-lanes\\3"), "fuyu");
  assert.equal(sessionProject("E:\\Projects\\fuyu-lane-2"), "fuyu");
  assert.equal(sessionProject("/home/me/repo/.claude/worktrees/fix-tabs"), "repo");
  assert.equal(sessionProject("E:\\Projects\\-lanes\\3"), "3");
  assert.equal(sessionProject("E:\\Projects\\build\\3"), "3");
  assert.equal(modelLabel("Opus 5.5", "medium"), "Opus 5.5 · Medium");
  assert.equal(modelLabel("gpt-6-astra", null), "gpt-6-astra");
  assert.equal(modelLabel(null, null), null);
  assert.equal(sessionAge(1_000_000, 1_000_000 + 59_000), "1m");
  assert.equal(sessionAge(1_000_000, 1_000_000 + 125_000), "2m");
  assert.equal(sessionAge(2_000_000, 1_000_000), "1m");
  assert.equal(sessionAge(0, 90 * 60_000), "1h");
  assert.equal(sessionAge(0, 2758 * 60_000), "1d");
});

test("the Agent page follows the AI Agent switch", () => {
  const features = { todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true };
  assert.equal(resolveIslandPage("agents", features), "agents");
  assert.equal(resolveIslandPage("agents", { ...features, agents: false }), "todo");
  const onlyAgents = { todo: false, music: false, clipboard: false, shelf: false, qq: false, wechat: false, qqMail: false, agents: true };
  assert.equal(resolveIslandPage("todo", onlyAgents), "agents");
});

test("Agent page rows and the Agent settings", async () => {
  const { getAgentPageExpandedHeight } = await import("../../../src/desktop/ui/features/agent-status/islandLayout.ts");
  const { normalizeSettings, DEFAULT_SETTINGS } = await import("../../../src/desktop/ui/lib/settings/settings.ts");
  assert.equal(getAgentPageExpandedHeight(3), 312);
  assert.equal(getAgentPageExpandedHeight(4) - getAgentPageExpandedHeight(3), 80);
  assert.equal(getAgentPageExpandedHeight(4, 0, "bento") - getAgentPageExpandedHeight(3, 0, "bento"), 80);
  assert.equal(getAgentPageExpandedHeight(4, 0, "minimal") - getAgentPageExpandedHeight(3, 0, "minimal"), 46);
  assert.equal(DEFAULT_SETTINGS.agentSessionView, "focused");
  assert.equal(normalizeSettings({ agentSessionView: "split" }).agentSessionView, "split");
  assert.equal(normalizeSettings({ agentSessionView: "projects" }).agentSessionView, "projects");
  assert.equal(normalizeSettings({ agentSessionView: "list" }).agentSessionView, "focused");
  assert.equal(normalizeSettings({ agentSessionView: "cards" }).agentSessionView, "bento");
  assert.equal(normalizeSettings({ agentSessionView: "compact" }).agentSessionView, "minimal");
  assert.equal(normalizeSettings({ agentSessionView: "tiles" }).agentSessionView, "focused");
  assert.equal(DEFAULT_SETTINGS.agentSessionSort, "status");
  assert.equal(normalizeSettings({ agentSessionSort: "firstSeen" }).agentSessionSort, "firstSeen");
  assert.equal(normalizeSettings({ agentSessionGroup: "project" }).agentSessionGroup, "project");
  assert.equal(normalizeSettings({ agentSessionGroup: "tree" }).agentSessionGroup, "computer");
  assert.equal(DEFAULT_SETTINGS.agentArchiveMotion, "dissolve");
  assert.equal(normalizeSettings({ agentArchiveMotion: "slide" }).agentArchiveMotion, "slide");
  assert.equal(normalizeSettings({ agentArchiveMotion: "explode" }).agentArchiveMotion, "dissolve");
  assert.equal(DEFAULT_SETTINGS.agentCardEffects, "sparkle");
  assert.equal(normalizeSettings({ agentCardEffects: "off" }).agentCardEffects, "off");
  assert.equal(normalizeSettings({ agentCardEffects: "orbit" }).agentCardEffects, "orbit");
  assert.equal(normalizeSettings({ agentCardEffects: "rainbow" }).agentCardEffects, "sparkle");

  assert.equal("agentVisibleRows" in normalizeSettings({ agentVisibleRows: 4 }), false);

  assert.equal(DEFAULT_SETTINGS.agentShowElapsed, false);
  assert.equal(normalizeSettings({}).agentShowElapsed, false);
  assert.equal(normalizeSettings({ agentShowElapsed: true }).agentShowElapsed, true);
  assert.equal(DEFAULT_SETTINGS.agentHideClosed, true);
  assert.equal(normalizeSettings({}).agentHideClosed, true);
  assert.equal(normalizeSettings({ agentHideClosed: false }).agentHideClosed, false);
  assert.equal(DEFAULT_SETTINGS.agentOrcaSessions, true);
  assert.equal(normalizeSettings({}).agentOrcaSessions, true);
  assert.equal(normalizeSettings({ agentOrcaSessions: false }).agentOrcaSessions, false);
  assert.equal(DEFAULT_SETTINGS.agentSessionHours, 24);
});

test("plugins rename an agent's effort for display only", () => {
  const labels = { claudeCode: { medium: "xhigh", high: "max" } };
  assert.equal(shownEffort("claudeCode", "medium", labels), "xhigh");
  assert.equal(shownEffort("claudeCode", "High", labels), "max");
  assert.equal(shownEffort("claudeCode", "low", labels), "low");
  assert.equal(shownEffort("codex", "medium", labels), "medium");
  assert.equal(shownEffort("claudeCode", null, labels), null);
  assert.equal(modelLabel("Opus 5.5", shownEffort("claudeCode", "medium", labels)), "Opus 5.5 · Xhigh");
});

test("sessions arrange by light or time, under computer, project or no headings", async () => {
  const { arrangeSessions } = await import("../../../src/desktop/ui/features/agent-status/sessionList.ts");
  const s = (id, updatedAt, phase = "completed", extra = {}) => ({ provider: "claudeCode", sessionId: id, phase, updatedAt, cwd: null, ...extra });
  const ids = (groups) => groups.map((group) => [group.host, group.project, group.sessions.map((session) => session.sessionId)]);
  const sessions = [
    s("done", 50),
    s("asks", 10, "completed", { replyAsks: true }),
    s("waits", 20, "waiting", { remoteHost: "zcm6", cwd: "/home/u/fuyu" }),
    s("runs", 40, "running", { cwd: "E:/fuyu-lanes/3" }),
    s("old", 30, "running", { remoteHost: "nc-e" }),
  ];
  assert.deepEqual(ids(arrangeSessions(sessions, "status", "computer")), [
    [null, null, ["asks", "runs", "done"]],
    ["zcm6", null, ["waits"]],
    ["nc-e", null, ["old"]],
  ]);
  assert.deepEqual(ids(arrangeSessions(sessions, "recent", "none")), [[null, null, ["done", "runs", "old", "waits", "asks"]]]);
  assert.deepEqual(ids(arrangeSessions(sessions, "status", "project")), [
    ["zcm6", "fuyu", ["waits"]],
    [null, null, ["asks", "done"]],
    [null, "fuyu", ["runs"]],
    ["nc-e", null, ["old"]],
  ]);
  assert.deepEqual(ids(arrangeSessions([s("x", 1, "running", { remoteHost: "zcm6" })], "status", "computer")), [["zcm6", null, ["x"]]]);
  assert.deepEqual(arrangeSessions([], "status", "computer"), []);
  const first = [s("a", 100), s("b", 200)];
  assert.deepEqual(ids(arrangeSessions(first, "firstSeen", "none"))[0][2], ["b", "a"]);
  assert.deepEqual(ids(arrangeSessions([s("a", 900), s("b", 200), s("c", 300)], "firstSeen", "none"))[0][2], ["c", "b", "a"]);
});

test("the provider filter hides Codex or Claude Code but always shows WorkBuddy, Antigravity and DeepSeek Harness", () => {
  const list = [session(), session({ provider: "codex", sessionId: "c" }), session({ provider: "workbuddy", sessionId: "w" }), session({ provider: "antigravity", sessionId: "a" }), session({ provider: "dsh", sessionId: "d" })];
  const ids = (filter) => filterSessions(list, filter).map((item) => item.sessionId);
  assert.deepEqual(ids({ claudeCode: true, codex: true }), ["s1", "c", "w", "a", "d"]);
  assert.deepEqual(ids({ claudeCode: false, codex: true }), ["c", "w", "a", "d"]);
  assert.deepEqual(ids({ claudeCode: true, codex: false }), ["s1", "w", "a", "d"]);
  assert.equal(shownEffort("workbuddy", "high", { claudeCode: { high: "max" } }), "high");
  assert.equal(shownEffort("dsh", "high", { claudeCode: { high: "max" } }), "high");
});
