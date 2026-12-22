import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTestHost } from "../../../packages/plugin-base/src/testing/index.mjs";
import { build } from "../../../packages/plugin-cli/src/index.mjs";
import { todosV1 } from "../../../packages/plugin-services/src/index.mjs";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/todo-ring", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-todo-ring-overdue-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const todo = (id, title, completed = false) => ({ id, title, completed, createdAt: 0 });

test("a to-do carried over and finished on a later day is no longer overdue, one reopened after that still is", async (t) => {
  const plugin = (await build(PLUGIN_DIR, { official: true, allowExperimental: true, outDir: join(scratch, "built") })).outDir;
  const today = "2026-11-19";
  const byDate = {
    "2026-11-16": [todo("a@16", "Fix bike"), todo("b@16", "Call mom", true)],
    "2026-11-17": [todo("a@17", "Fix bike", true)],
    "2026-11-18": [todo("c@18", "Call mom")],
    [today]: [todo("d", "Buy milk")],
  };
  const host = await createTestHost({
    plugin,
    data: { "todo-ring.json": { settings: { scope: "overdue" } } },
    services: [[todosV1, {
      list: ({ date } = {}) => ({ date: date ?? today, todos: byDate[date ?? today], scheduled: [], activeTodoId: null }),
      days: () => ({
        days: Object.entries(byDate).filter(([date]) => date !== today).map(([date, items]) => ({
          date, total: items.length, completed: items.filter((item) => item.completed).length, hasNote: false, archived: true,
        })),
      }),
    }]],
  });
  t.after(() => host.stop());
  const state = await host.call("snapshot");
  assert.equal(state.total, 2);
  assert.deepEqual(state.next.map((item) => [item.title, item.overdueFrom ?? null]), [["Call mom", "2026-11-18"], ["Buy milk", null]]);
});
