import assert from "node:assert/strict";
import { test } from "node:test";
import { loadPhone, secureStore } from "./phoneRuntime.mjs";

await loadPhone();
const { setDemoMode } = await import("../../../src/mobile/src/core/demoGuard.ts");
const { buildComputerGroups } = await import("../../../src/mobile/src/ui/home/computerGroups.ts");
const {
  applySessionFilter,
  countMultiComputerFilters,
  filterComputerGroups,
  readSessionFilter,
  shouldShowSessionFilters,
} = await import("../../../src/mobile/src/ui/home/sessionFilters.ts");
const { SESSION_FILTER_KEY, sessionFilterStore } = await import("../../../src/mobile/src/ui/home/sessionFilterStore.ts");

const session = (sessionId, light, updatedAt = 100) => ({ sessionId, light, updatedAt });
const computer = (id, state) => ({ id, state, paired: { desktop: { id, name: id } } });

test("readSessionFilter accepts valid filter ids and falls back to all", () => {
  assert.equal(readSessionFilter("all"), "all");
  assert.equal(readSessionFilter("needs"), "needs");
  assert.equal(readSessionFilter("running"), "running");
  assert.equal(readSessionFilter(null), "all");
  assert.equal(readSessionFilter(undefined), "all");
  assert.equal(readSessionFilter("other"), "all");
  assert.equal(readSessionFilter(42), "all");
  assert.equal(readSessionFilter({}), "all");
});

test("countMultiComputerFilters sums across computers without mixing same sessionIds", () => {
  const macSessions = [session("s-1", "done"), session("s-2", "working")];
  const pcSessions = [session("s-1", "done")];
  const counts = countMultiComputerFilters([
    { sessions: macSessions, pending: new Map([["s-1", 1]]) },
    { sessions: pcSessions, pending: new Map() },
  ]);
  assert.deepEqual(counts, { all: 3, needs: 1, running: 1 });
  assert.equal(shouldShowSessionFilters(counts, "all"), true);
});

test("filterComputerGroups hides empty computers when filtered and keeps loading computers", () => {
  const mac = computer("mac", "online");
  const pc = computer("pc", "online");
  const win = computer("win", "online");
  const off = computer("off", "offline");
  const raw = {
    mac: [session("s-1", "needs", 10), session("s-2", "done", 20)],
    pc: [session("s-3", "done", 30)],
  };

  const buildFiltered = (filter, hasQuery, failed = {}, timedOut = {}) => {
    const groups = buildComputerGroups(
      [mac, pc, win, off],
      (id) => (raw[id] ? applySessionFilter(raw[id], new Map(), filter) : undefined),
      () => new Map(),
    );
    return filterComputerGroups(groups, { filter, hasQuery, failed, timedOut });
  };

  const allGroups = buildFiltered("all", false);
  assert.deepEqual(allGroups.map((group) => group.computer.id), ["mac", "pc", "win", "off"]);

  const needsGroups = buildFiltered("needs", false);
  assert.deepEqual(needsGroups.map((group) => group.computer.id), ["mac", "win"]);
  assert.deepEqual(needsGroups[0].sessions.map((item) => item.sessionId), ["s-1"]);
  assert.deepEqual(needsGroups[1].sessions, []);

  const needsWhenWinFailed = buildFiltered("needs", false, { win: "RPC_FAILED" });
  assert.deepEqual(needsWhenWinFailed.map((group) => group.computer.id), ["mac"]);

  const runningEmpty = buildFiltered("running", false, {}, { win: true });
  assert.deepEqual(runningEmpty, []);

  const searchEmptyPc = buildFiltered("all", true, { win: "ERR" });
  assert.deepEqual(searchEmptyPc.map((group) => group.computer.id), ["mac", "pc"]);
});

test("sessionFilterStore remembers the last filter and isolates demo mode changes", async () => {
  secureStore.clear();
  setDemoMode(false);
  await sessionFilterStore.set("all");
  assert.equal(sessionFilterStore.get(), "all");

  await sessionFilterStore.set("needs");
  assert.equal(sessionFilterStore.get(), "needs");
  assert.equal(JSON.parse(secureStore.get(SESSION_FILTER_KEY)), "needs");

  setDemoMode(true);
  await sessionFilterStore.set("running");
  assert.equal(sessionFilterStore.get(), "running");
  assert.equal(JSON.parse(secureStore.get(SESSION_FILTER_KEY)), "needs");

  setDemoMode(false);
  assert.equal(sessionFilterStore.get(), "needs");

  await sessionFilterStore.set("all");
  assert.equal(JSON.parse(secureStore.get(SESSION_FILTER_KEY)), "all");
});
