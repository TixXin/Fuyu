import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { checkExactRealSlot, checkZeroDisabledFeatureChunks } from "../../../scripts/regression/dist-window-smoke.mjs";
import {
  computeExpectedDefaultSlots,
  createDistServer,
  featureOwnedChunksFor,
  findChunkCycles,
} from "../../../scripts/regression/distWindowSmokeEnv.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");

test("computeExpectedDefaultSlots extracts default-enabled island and settings registrations from repository AST", () => {
  const expected = computeExpectedDefaultSlots(ROOT);
  assert.ok(expected.catalog.length >= 34);
  const islandRunners = expected.islandBySlot["island.runner/v1"] ?? [];
  assert.ok(islandRunners.includes("todos.runner"));
  assert.ok(islandRunners.includes("calendar.runner"));
  assert.ok(islandRunners.includes("agent-status.runner"));
  assert.ok(islandRunners.includes("status-light.runner"));
  assert.equal(islandRunners.includes("claude-usage.rings"), false);
  assert.ok((expected.islandBySlot["island.page/v1"] ?? []).includes("todo"));
  assert.ok((expected.islandBySlot["island.page/v1"] ?? []).includes("panel:fuyu"));
  assert.ok((expected.islandBySlot["island.widget/v1"] ?? []).includes("todos"));
  assert.ok((expected.islandBySlot["island.widget/v1"] ?? []).includes("pomodoro"));
  assert.ok(expected.settingsRunners.includes("desktop-widgets.bridge"));
  assert.ok(expected.settingsRunners.includes("todos.save-directory"));
  assert.ok(expected.settingsCategories.includes("generalSync"));
  assert.equal(expected.settingsCategories.includes("actions"), true);
  assert.ok(expected.settingsSections.includes("appearance.desktopWidgets"));
  assert.ok(expected.settingsSections.includes("islandLayout.item.todos-count"));
  assert.ok(expected.settingsLazySectionIds.includes("theme.market"));
});

test("checkExactRealSlot catches lazy placeholders, missing ids, and unexpected extra ids", () => {
  const okFailures = [];
  checkExactRealSlot(
    okFailures,
    "mounted",
    [
      { id: "calendar.runner", placeholder: false },
      { id: "todos.runner", placeholder: false },
      { id: "generalSync", placeholder: true },
    ],
    ["calendar.runner", "generalSync", "todos.runner"],
    { allowPlaceholdersFor: new Set(["generalSync"]) },
  );
  assert.deepEqual(okFailures, []);

  const badFailures = [];
  checkExactRealSlot(
    badFailures,
    "island.runner/v1",
    [
      { id: "todos.runner", placeholder: true },
      { id: "extra.runner", placeholder: false },
    ],
    ["calendar.runner", "todos.runner"],
  );
  assert.equal(badFailures.length, 2);
  assert.match(badFailures[0], /missing=\[calendar\.runner\], extra=\[extra\.runner\]/);
  assert.match(badFailures[1], /still lazy placeholders instead of real components: \[todos\.runner\]/);
});

test("checkZeroDisabledFeatureChunks enforces 0 requests for every feature-owned chunk and rejects leaked or unmapped chunks", () => {
  const catalog = [
    { id: "calendar", root: "calendar" },
    { id: "music", root: "media" },
  ];
  const chunkIndex = {
    "/assets/desktop-shell.js": {
      imports: [],
      modules: [
        "/repo/src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp.tsx",
        "/repo/src/desktop/ui/features/calendar/plugin/widgets.ts",
        "/repo/src/desktop/ui/features/calendar/plugin/owner.ts",
      ],
    },
    "/assets/calendar-widget.js": {
      imports: ["/assets/desktop-shell.js"],
      modules: [
        "/repo/src/desktop/ui/features/calendar/plugin/widget.tsx",
        "/repo/src/desktop/ui/features/calendar/CalendarCard.tsx",
      ],
    },
    "/assets/calendar-runner.js": {
      imports: ["/assets/desktop-shell.js"],
      modules: ["/repo/src/desktop/ui/features/calendar/plugin/runners.tsx"],
    },
  };

  assert.deepEqual(
    [...featureOwnedChunksFor(chunkIndex, "calendar")].sort(),
    ["/assets/calendar-runner.js", "/assets/calendar-widget.js"],
  );

  const passFailures = [];
  checkZeroDisabledFeatureChunks(
    passFailures,
    "desktop-widgets (calendar off)",
    chunkIndex,
    catalog,
    ["calendar"],
    ["/assets/desktop-shell.js", "/assets/calendar-widget.js", "/assets/calendar-runner.js"],
    ["/assets/desktop-shell.js"],
  );
  assert.deepEqual(passFailures, []);

  const leakedFailures = [];
  checkZeroDisabledFeatureChunks(
    leakedFailures,
    "desktop-widgets (calendar off)",
    chunkIndex,
    catalog,
    ["calendar"],
    ["/assets/desktop-shell.js", "/assets/calendar-widget.js", "/assets/calendar-runner.js"],
    ["/assets/desktop-shell.js", "/assets/calendar-runner.js"],
  );
  assert.equal(leakedFailures.length, 1);
  assert.match(leakedFailures[0], /expected 0 feature chunk requests for disabled calendar.*\/assets\/calendar-runner\.js/);

  const unmappedFailures = [];
  checkZeroDisabledFeatureChunks(
    unmappedFailures,
    "side-dock (music off)",
    chunkIndex,
    catalog,
    ["music"],
    ["/assets/desktop-shell.js"],
    ["/assets/desktop-shell.js"],
  );
  assert.equal(unmappedFailures.length, 1);
  assert.match(unmappedFailures[0], /mapped 0 feature chunks for music/);
});

test("findChunkCycles detects circular static chunk imports and passes acyclic graphs", () => {
  assert.deepEqual(
    findChunkCycles({
      "/a.js": { imports: ["/b.js"], modules: [] },
      "/b.js": { imports: ["/c.js"], modules: [] },
      "/c.js": { imports: [], modules: [] },
    }),
    [],
  );
  const cycles = findChunkCycles({
    "/a.js": { imports: ["/b.js"], modules: [] },
    "/b.js": { imports: ["/a.js"], modules: [] },
  });
  assert.equal(cycles.length, 1);
  assert.deepEqual(cycles[0], ["/a.js", "/b.js", "/a.js"]);
});

test("createDistServer snapshots pre-first-frame JS metrics separately from post-first-frame requests", async () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "fuyu-dist-server-test-"));
  try {
    writeFileSync(path.join(dir, "index.html"), "<!doctype html><script type=module src=/entry.js></script>");
    writeFileSync(path.join(dir, "entry.js"), "export const entry = 1;\n");
    writeFileSync(path.join(dir, "style.css"), "body { margin: 0; }\n");
    writeFileSync(path.join(dir, "lazy.js"), "export const lazy = 2;\n");

    const server = createDistServer(dir);
    const baseUrl = await server.listen();
    try {
      await fetch(`${baseUrl}/`);
      await fetch(`${baseUrl}/entry.js`);
      await fetch(`${baseUrl}/entry.js`);
      await fetch(`${baseUrl}/style.css`);
      const milestone = await fetch(`${baseUrl}/__milestone/first_frame`);
      assert.equal(milestone.status, 204);
      await fetch(`${baseUrl}/lazy.js`);

      const firstFrame = server.firstFrameJsMetrics();
      const total = server.jsMetrics();
      assert.equal(firstFrame.chunks, 1);
      assert.equal(total.chunks, 2);
      assert.ok(total.rawBytes > firstFrame.rawBytes);
      assert.deepEqual(server.jsPaths(), ["/entry.js", "/lazy.js"]);
    } finally {
      await server.close();
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
