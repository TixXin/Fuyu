import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { ROSTER_KEY, rosterItemOf, rosterPrint, startRosterMirror } from "../../../src/desktop/ui/features/updater/host/rosterMirror.mjs";
import { rosterGaps } from "../../../src/desktop/ui/lib/plugin-roster/roster.ts";

const X = "@ann/x";
const Y = "@ann/y";
const cleanup = [];
after(() => cleanup.forEach((step) => step()));

const entry = (id, config, more = {}) => ({ id, source: "market", enabled: true, ...(config ? { config } : {}), ...more });
const manualPrint = (id) => rosterPrint(rosterItemOf({ id, source: "manual", enabled: true, config: null }));
const settle = () => new Promise((resolve) => setTimeout(resolve, 20));

function computer({ roster = [], local = null, plugins = {} } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-roster-pc-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "roster-local.json");
  if (local) writeFileSync(file, JSON.stringify(local));
  const pc = { roster, plugins, writes: 0, failing: null, warned: [] };
  const list = () => Object.keys(pc.plugins).map((id) => ({ id, source: "market", enabled: true }));
  pc.installed = () => list().map((item) => ({ ...item, config: pc.plugins[item.id] }));
  pc.record = () => (existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null);
  pc.run = async () => {
    const stop = startRosterMirror(
      {
        dataDir: dir,
        logger: () => ({ warn: (error) => pc.warned.push(error.code) }),
        rust: {
          call: async (method, params) => {
            assert.equal(params.key, ROSTER_KEY);
            if (method === "settings.writeKey") {
              pc.roster = JSON.parse(params.after);
              pc.writes += 1;
            }
            return { value: JSON.stringify(pc.roster) };
          },
        },
      },
      {},
      {
        get: async ({ id }) => {
          if (pc.failing) throw Object.assign(new Error(pc.failing), { code: pc.failing });
          return { values: pc.plugins[id] };
        },
      },
      { installed: list },
    );
    await settle();
    stop();
  };
  return pc;
}

const FIRST_RUNS = [
  { name: "nothing listed yet: this computer's plugin is added", plugins: { [X]: { v: "here" } }, roster: [], after: [entry(X, { v: "here" })] },
  { name: "listed the same: nothing is written", plugins: { [X]: { v: "here" } }, roster: [entry(X, { v: "here" })], after: [entry(X, { v: "here" })], writes: 0 },
  { name: "listed with other settings: the entry stays and the user is asked", plugins: { [X]: { v: "here" } }, roster: [entry(X, { v: "there" })], after: [entry(X, { v: "there" })], writes: 0, differing: [X] },
  { name: "listed but not installed here: the entry stays and is offered", plugins: {}, roster: [entry(X, { v: "there" })], after: [entry(X, { v: "there" })], writes: 0, missing: [X] },
  { name: "an old record of a plugin that is gone here does not delete the entry", local: { seen: { [X]: manualPrint(X) }, dismissed: [] }, plugins: {}, roster: [entry(X, { v: "there" })], after: [entry(X, { v: "there" })], writes: 0, missing: [X] },
  { name: "an old record of a plugin that differs here does not overwrite the entry", local: { seen: { [X]: manualPrint(X) }, dismissed: [] }, plugins: { [X]: { v: "here" } }, roster: [entry(X, { v: "there" })], after: [entry(X, { v: "there" })], writes: 0, differing: [X] },
  { name: "both computers' plugins end up listed", plugins: { [Y]: { v: "here" } }, roster: [entry(X, { v: "there" })], after: [entry(X, { v: "there" }), entry(Y, { v: "here" })], missing: [X] },
];

for (const { name, plugins, roster, local, after: expected, writes, differing = [], missing = [] } of FIRST_RUNS) {
  test(`first run after the fix, ${name}`, async () => {
    const pc = computer({ plugins: structuredClone(plugins), roster: structuredClone(roster), local });
    await pc.run();
    assert.deepEqual(pc.roster, expected);
    if (writes !== undefined) assert.equal(pc.writes, writes);
    assert.deepEqual(pc.plugins, plugins, "the mirror never changes a plugin's own settings");
    const gaps = rosterGaps(pc.roster, { seen: {}, dismissed: [] }, pc.installed());
    assert.deepEqual([gaps.differing.map((item) => item.id), gaps.missing.map((item) => item.id)], [differing, missing]);
  });
}

test("an old record is replaced once, keeps what the user dismissed, and later changes and removals here count again", async () => {
  const pc = computer({ plugins: { [X]: { v: 1 } }, roster: [entry(X, { v: 0 })], local: { seen: { [Y]: manualPrint(Y) }, dismissed: ["@ann/no"] } });
  await pc.run();
  assert.deepEqual(pc.record().dismissed, ["@ann/no"]);
  assert.deepEqual(Object.keys(pc.record().seen), [X]);
  pc.plugins[X] = { v: 2 };
  await pc.run();
  assert.deepEqual(pc.roster, [entry(X, { v: 2 })]);
  delete pc.plugins[X];
  await pc.run();
  assert.deepEqual(pc.roster, []);
});

test("one updated computer and one that still cannot write: neither loses an entry or a setting when the second one updates", async () => {
  const a = computer({ plugins: { [X]: { v: "a" } } });
  const b = computer({ plugins: { [X]: { v: "b" }, [Y]: { v: "b" } } });
  await a.run();
  b.roster = structuredClone(a.roster);
  b.failing = "forbidden";
  await b.run();
  assert.deepEqual([b.roster, b.record(), b.warned], [[entry(X, { v: "a" })], null, ["forbidden"]]);

  b.failing = null;
  await b.run();
  assert.deepEqual(b.roster, [entry(X, { v: "a" }), entry(Y, { v: "b" })]);
  a.roster = structuredClone(b.roster);
  await a.run();
  assert.deepEqual(a.roster, b.roster);

  delete a.plugins[X];
  await a.run();
  assert.deepEqual(a.roster, [entry(Y, { v: "b" })]);
  b.roster = structuredClone(a.roster);
  await b.run();
  assert.deepEqual(b.roster, [entry(Y, { v: "b" }), entry(X, { v: "b" })], "a computer that still has the plugin lists it again");
  assert.deepEqual([a.plugins, b.plugins], [{}, { [X]: { v: "b" }, [Y]: { v: "b" } }]);
});
