import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { check, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { SNAP_LAYOUTS } from "../../../packages/plugin-services/src/index.mjs";
import { COMMANDS, KEYBINDINGS, LAYOUTS, detectLayout, planSnap, snapRect } from "../../../plugins/v3/official/window-snap/src/model.ts";

const DIR = fileURLToPath(new URL("../../../plugins/v3/official/window-snap", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-window-snap-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const work = { x: 0, y: 25, width: 1511, height: 957 };
const other = { x: 1511, y: 0, width: 1920, height: 1040 };
const displays = [
  { id: "1", rect: { x: 0, y: 0, width: 1511, height: 982 }, workArea: work, scale: 2, primary: true },
  { id: "2", rect: { x: 1511, y: 0, width: 1920, height: 1080 }, workArea: other, scale: 1, primary: false },
];
const windowAt = (rect, extra = {}) => ({ id: "7", title: "Draft", app: "Notes", pid: 9, rect, display: "1", focused: true, minimized: false, maximized: false, ...extra });

test("window-snap computes the same rectangles as the host for every layout", () => {
  assert.deepEqual([...LAYOUTS], [...SNAP_LAYOUTS]);
  const current = { x: 100, y: 100, width: 800, height: 600 };
  assert.deepEqual(snapRect(work, "right-half", current), { x: 755, y: 25, width: 756, height: 957 });
  assert.deepEqual(snapRect(work, "bottom-left", current), { x: 0, y: 503, width: 755, height: 479 });
  assert.deepEqual(snapRect(work, "top-right", current), { x: 755, y: 25, width: 756, height: 478 });
  assert.deepEqual(snapRect(work, "center", current), { x: 356, y: 204, width: 800, height: 600 });
  assert.deepEqual(snapRect(work, "maximize", current), work);
});

test("moving to another display keeps a snapped layout and centers anything else", () => {
  const snapped = { windows: [windowAt(snapRect(work, "top-right", work))], displays, at: 1 };
  assert.deepEqual(planSnap(snapped, "next-display"), { id: "7", layout: "top-right", display: "next" });
  const loose = { windows: [windowAt({ x: 40, y: 80, width: 500, height: 400 })], displays, at: 1 };
  assert.deepEqual(planSnap(loose, "previous-display"), { id: "7", layout: "center", display: "previous" });
  assert.equal(detectLayout(windowAt(work, { maximized: true }), work), "maximize");
  assert.equal(planSnap({ ...loose, displays: displays.slice(0, 1) }, "next-display"), "one-display");
});

test("only the focused, visible window is snapped", () => {
  assert.equal(planSnap({ windows: [windowAt(work, { focused: false })], displays, at: 1 }, "left-half"), "no-window");
  assert.equal(planSnap({ windows: [windowAt(work, { minimized: true })], displays, at: 1 }, "left-half"), "no-window");
  assert.deepEqual(planSnap({ windows: [windowAt(work)], displays, at: 1 }, "left-half"), { id: "7", layout: "left-half", display: "current" });
});

test("window-snap declares every command it registers and stays out of the market while experimental", async () => {
  const market = await check(DIR, { official: true, allowExperimental: false });
  assert.ok(!market.ok && market.errors.some((item) => item.path === "fuyu.experimental"));
  const result = await check(DIR, { official: true, allowExperimental: true });
  assert.deepEqual(result.errors, []);
  const packed = await pack(DIR, { official: true, allowExperimental: true, outDir: join(scratch, "out"), packDir: join(scratch, "pack") });
  const declared = packed.manifest.fuyu.commands.map((command) => [command.id, command.keybinding]);
  assert.deepEqual(declared, COMMANDS.map((command) => [command, KEYBINDINGS[command]]));
  assert.deepEqual(packed.manifest.fuyu.permissions, ["windows:read", "windows:write"]);
});
