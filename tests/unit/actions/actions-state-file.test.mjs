import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { open, until } from "./actionsHostKit.mjs";

const NOTE = { format: 1, id: "local/note0001", title: "Note", accepts: { input: "none" }, steps: [{ type: "show", text: "one" }] };
const FILES = { "local~note0001.fuyu-action.json": JSON.stringify(NOTE) };
const OFF = JSON.stringify({ version: 1, confirmed: {}, params: { [NOTE.id]: { city: "Rome" } }, disabled: { [NOTE.id]: true } });

async function openWith(prepare) {
  let home;
  const opened = await open(FILES, {
    prepare: (dataDir) => {
      home = join(dataDir, "actions");
      mkdirSync(home, { recursive: true });
      prepare(home);
    },
  });
  const read = (name) => readFileSync(join(home, name), "utf8");
  const isOff = async () => !(await opened.actions.list({})).actions[0].enabled;
  return { ...opened, home, read, isOff, kept: () => readdirSync(home).filter((name) => name.startsWith("state.json.bad-")) };
}

test("choices about actions come back from the last good copy when their file is damaged", async () => {
  const { actions, read, isOff, kept } = await openWith((home) => {
    writeFileSync(join(home, "state.json"), '{"version":1,"conf');
    writeFileSync(join(home, "state.json.bak"), OFF);
  });
  assert.equal(await isOff(), true);
  assert.deepEqual(kept().map(read), ['{"version":1,"conf']);
  await actions.setEnabled({ id: NOTE.id, enabled: true });
  assert.deepEqual(JSON.parse(read("state.json")).params, { [NOTE.id]: { city: "Rome" } });
  assert.equal(read("state.json.bak"), read("state.json"));
});

test("a damaged file without a copy is kept before new choices are saved", async () => {
  const { actions, read, kept } = await openWith((home) => writeFileSync(join(home, "state.json"), "[]"));
  await actions.setEnabled({ id: NOTE.id, enabled: false });
  assert.deepEqual(kept().map(read), ["[]"]);
  assert.deepEqual(JSON.parse(read("state.json")).disabled, { [NOTE.id]: true });
});

test("while the file cannot be read nothing runs or changes, and it is read again within a minute", async (t) => {
  const real = globalThis.setTimeout;
  const late = [];
  globalThis.setTimeout = (run, ms, ...args) => (ms === 60_000 ? (late.push(run), real(() => undefined, 0)) : real(run, ms, ...args));
  t.after(() => {
    globalThis.setTimeout = real;
  });
  const { actions, home, isOff, kept, actionsDir } = await openWith((folder) => {
    mkdirSync(join(folder, "state.json"));
    writeFileSync(join(folder, "state.json", "inside"), "mine");
  });
  await actions.list({});
  const busy = { code: "state-unreadable" };
  await assert.rejects(actions.run({ id: NOTE.id }), busy);
  await assert.rejects(actions.setEnabled({ id: NOTE.id, enabled: false }), busy);
  await assert.rejects(actions.save({ doc: { ...NOTE, title: "Other" } }), busy);
  await assert.rejects(actions.remove({ id: NOTE.id }), busy);
  assert.equal(JSON.parse(readFileSync(join(actionsDir, "local~note0001.fuyu-action.json"), "utf8")).title, "Note");
  assert.equal(readFileSync(join(home, "state.json", "inside"), "utf8"), "mine");
  assert.equal(existsSync(join(home, "state.json.bak")), false);

  const aMinuteLater = () => late.splice(0).forEach((run) => run());
  aMinuteLater();
  await assert.rejects(actions.run({ id: NOTE.id }), busy);
  renameSync(join(home, "state.json"), join(home, "elsewhere"));
  writeFileSync(join(home, "state.json"), OFF);
  assert.equal(await until(() => (aMinuteLater(), isOff())), true);
  await assert.rejects(actions.run({ id: NOTE.id, surface: "hotkey" }), { code: "unavailable" });
  assert.deepEqual(kept(), []);
});
