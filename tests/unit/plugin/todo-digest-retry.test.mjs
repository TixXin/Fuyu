import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTestHost } from "../../../packages/plugin-base/src/testing/index.mjs";
import { build } from "../../../packages/plugin-cli/src/index.mjs";
import { todosV1 } from "../../../packages/plugin-services/src/index.mjs";
import { METHODS } from "../../../plugins/v3/official/todo-digest/src/model.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/todo-digest", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-todo-digest-retry-"));
const DATE = "2026-11-19";
const EVENING = new Date(2026, 10, 19, 22, 30).getTime();
const TICK_MS = 30_000;
const realNow = Date.now;
let plugin;

before(async () => {
  plugin = (await build(PLUGIN_DIR, { official: true, allowExperimental: true, outDir: join(scratch, "built") })).outDir;
});
afterEach(() => {
  Date.now = realNow;
});
after(() => rmSync(scratch, { recursive: true, force: true }));

async function start(autoWrite) {
  Date.now = () => EVENING;
  const day = { broken: true, note: "", writes: 0 };
  const guard = () => {
    if (day.broken) throw new Error("not-ready");
  };
  const host = await createTestHost({
    plugin,
    data: { "todo-digest.json": { settings: { autoWrite, autoTime: "22:00" }, lastAutoDate: "2026-11-18" } },
    services: [[todosV1, {
      list: () => {
        guard();
        return { date: DATE, todos: [{ id: "b", title: "Email Bob", completed: false, createdAt: 0 }], scheduled: [], activeTodoId: null };
      },
      note: () => ({ date: DATE, note: day.note }),
      setNote: ({ note }) => {
        day.note = note;
        day.writes += 1;
        return { date: DATE, note };
      },
    }]],
  });
  return { host, day };
}

test("an automatic digest that failed is written once the to-dos can be read, and only once that day", async (t) => {
  const { host, day } = await start(true);
  t.after(() => host.stop());
  await host.clock.advance(TICK_MS);
  assert.equal(day.writes, 0);
  day.broken = false;
  await host.clock.advance(4 * TICK_MS);
  assert.equal(day.writes, 1);
  assert.match(day.note, /Email Bob/);
  assert.equal(host.readJson("todo-digest.json").lastAutoDate, DATE);
});

test("the settings card recovers by itself after the to-dos could not be read", async (t) => {
  const { host, day } = await start(false);
  t.after(() => host.stop());
  day.broken = false;
  await host.clock.advance(TICK_MS);
  assert.equal((await host.call(METHODS.state)).error, null);
  day.broken = true;
  await assert.rejects(host.call(METHODS.writeDigest));
  assert.notEqual((await host.call(METHODS.state)).error, null);
  day.broken = false;
  await host.clock.advance(2 * TICK_MS);
  const state = await host.call(METHODS.state);
  assert.equal(state.error, null);
  assert.equal(state.openCount, 1);
});
