import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import { arrangeSessions } from "../../../src/desktop/ui/features/agent-status/sessionList.ts";
import {
  addBoundedSet,
  pruneExpiredMap,
  pruneMapByKeys,
  setBoundedMap,
  touchBoundedMap,
} from "../../../src/desktop/ui/lib/boundedCache.ts";
import { pruneWallpaperImages } from "../../../src/desktop/ui/lib/theme/wallpaperSlice.ts";

function fakeSession(id, updatedAt) {
  return {
    provider: "claude",
    sessionId: id,
    cwd: "E:/Projects/fuyu",
    title: id,
    model: null,
    effort: null,
    phase: "completed",
    updatedAt,
    lastMessage: null,
    turnStartedAt: null,
    lastPrompt: null,
    permissionMode: null,
    subagents: 0,
    replyMarker: null,
    replyAsks: [],
    backgroundTasks: 0,
    compacting: false,
    closed: false,
    contextTokens: null,
    contextPercent: null,
    host: null,
    currentTool: null,
    subagentList: [],
    remoteHost: null,
  };
}

test("setBoundedMap and touchBoundedMap enforce LRU eviction and invoke onEvict", () => {
  const map = new Map();
  const evicted = [];
  setBoundedMap(map, "a", 1, 2, (key, value) => evicted.push([key, value]));
  setBoundedMap(map, "b", 2, 2, (key, value) => evicted.push([key, value]));
  assert.equal(touchBoundedMap(map, "a"), 1);
  setBoundedMap(map, "c", 3, 2, (key, value) => evicted.push([key, value]));
  assert.deepEqual([...map.keys()], ["a", "c"]);
  assert.deepEqual(evicted, [["b", 2]]);
});

test("addBoundedSet keeps most recently inserted values within capacity", () => {
  const set = new Set();
  for (let i = 0; i < 10; i += 1) addBoundedSet(set, `id-${i}`, 3);
  assert.deepEqual([...set], ["id-7", "id-8", "id-9"]);
});

test("pruneExpiredMap removes stale entries while keeping fresh ones", () => {
  const map = new Map([
    ["old", { at: 1_000 }],
    ["fresh", { at: 9_000 }],
  ]);
  pruneExpiredMap(map, (entry) => 10_000 - entry.at >= 4_000);
  assert.deepEqual([...map.keys()], ["fresh"]);
});

test("pruneMapByKeys prefers evicting inactive keys before active keys", () => {
  const map = new Map([
    ["active-1", 1],
    ["stale-1", 2],
    ["stale-2", 3],
    ["active-2", 4],
  ]);
  pruneMapByKeys(map, new Set(["active-1", "active-2"]), 2);
  assert.deepEqual([...map.keys()], ["active-1", "active-2"]);
});

test("pruneWallpaperImages drops rotated wallpaper images and preserves reference when unchanged", () => {
  const current = new Map([
    ["wp://old-1", { id: 1 }],
    ["wp://active", { id: 2 }],
    ["wp://old-2", { id: 3 }],
  ]);
  const pruned = pruneWallpaperImages(current, new Set(["wp://active"]));
  assert.deepEqual([...pruned.keys()], ["wp://active"]);
  assert.equal(pruneWallpaperImages(pruned, new Set(["wp://active"])), pruned);
  assert.equal(pruneWallpaperImages(pruned, new Set()).size, 0);
});

test("arrangeSessions evicts stale firstSeenAt entries after many rotated sessions", () => {
  const first = fakeSession("old-session-0", 1_000);
  const anchor = fakeSession("anchor-session", 500);
  arrangeSessions([first, anchor], "firstSeen", "none");

  for (let i = 1; i <= 320; i += 1) {
    arrangeSessions([fakeSession(`rotated-${i}`, 10_000 + i), anchor], "firstSeen", "none");
  }

  const returned = fakeSession("old-session-0", 90_000);
  const middle = fakeSession("middle-session", 50_000);
  const arranged = arrangeSessions([returned, middle], "firstSeen", "none");
  assert.equal(arranged[0].sessions[0].sessionId, "old-session-0");
});

test("useHoverFocus clears focusout timer on unmount", () => {
  const source = fs.readFileSync("src/desktop/ui/windows/island/useHoverFocus.ts", "utf8");
  const focusOutBlock = source.slice(source.indexOf("handleFocusOut"));
  assert.match(focusOutBlock, /clearTimeout\s*\(/);
});

test("AgentProviderMenu delegates to RowMenu without unmanaged animation frames", () => {
  const source = fs.readFileSync("src/desktop/ui/features/agent-status/AgentProviderMenu.tsx", "utf8");
  assert.doesNotMatch(source, /requestAnimationFrame\s*\(/);
});

test("clipboard resident caches enforce bounded eviction", () => {
  for (const file of [
    "src/desktop/ui/features/clipboard/useLinkPreview.ts",
    "src/desktop/ui/features/clipboard/useAppIcon.ts",
    "src/desktop/ui/features/clipboard/ClipboardPreviewEditor.tsx",
  ]) {
    const source = fs.readFileSync(file, "utf8");
    assert.match(source, /setBoundedMap\s*\(/, file);
  }
  const preview = fs.readFileSync("src/desktop/ui/windows/clipboard/ClipboardPreviewWindow.tsx", "utf8");
  assert.match(preview, /addBoundedSet\s*\(/);
});

test("settings resident market image cache evicts old entries and PluginMenu cancels animation frame", () => {
  const market = fs.readFileSync("src/desktop/ui/windows/settings/marketImages.ts", "utf8");
  assert.match(market, /setBoundedMap\s*\(/);
  const menu = fs.readFileSync("src/desktop/ui/windows/settings/PluginMenu.tsx", "utf8");
  assert.match(menu, /cancelAnimationFrame\s*\(/);
});
