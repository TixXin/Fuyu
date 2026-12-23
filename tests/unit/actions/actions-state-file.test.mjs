import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { secretKey } from "../../../src/desktop/ui/features/actions/host/secrets.mjs";
import { LOOKUP, open, sleep, until } from "./actionsHostKit.mjs";

const NOTE = { format: 1, id: "local/note0001", title: "Note", accepts: { input: "none" }, steps: [{ type: "show", text: "one" }] };
const COPY = { format: 1, id: "local/copy0001", title: "Copy", accepts: { input: "text" }, surfaces: ["clipboard", "search"], keybinding: "Alt+9", steps: [{ type: "show", text: "{{input}}" }] };
const FILES = { "local~note0001.fuyu-action.json": JSON.stringify(NOTE), "local~copy0001.fuyu-action.json": JSON.stringify(COPY) };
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
  const isOff = async () => !(await opened.actions.list({})).actions.find((entry) => entry.id === NOTE.id).enabled;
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

for (const copy of [null, JSON.stringify({ version: 1, confirmed: {}, params: {} })]) test(`while the file cannot be read nothing runs or changes, and it is read again within a minute${copy ? ", also with a copy" : ""}`, async (t) => {
  const real = globalThis.setTimeout;
  const late = [];
  globalThis.setTimeout = (run, ms, ...args) => (ms === 60_000 ? (late.push(run), real(() => undefined, 0)) : real(run, ms, ...args));
  t.after(() => {
    globalThis.setTimeout = real;
  });
  const due = Date.now() - 5 * 60_000;
  const schedules = JSON.stringify({ version: 1, lastTickAt: due - 60_000, schedules: [NOTE.id, COPY.id].map((actionId, index) => ({ id: `sch_${index}`, actionId, enabled: true, input: "hi", trigger: { kind: "once", runAt: due }, catchUpMissed: true, notifyOnFailure: true, createdAt: 1, updatedAt: 1, lastRun: null })) });
  const { actions, pluginActions, clip, commands, home, isOff, kept, actionsDir, read } = await openWith((folder) => {
    if (copy) writeFileSync(join(folder, "state.json.bak"), copy);
    writeFileSync(join(folder, "schedules.json"), schedules);
    mkdirSync(join(folder, "state.json"));
    writeFileSync(join(folder, "state.json", "inside"), "mine");
  });
  const events = [];
  pluginActions.on("run", (event) => events.push(event));
  const shortcuts = async () => (await commands.list({})).items.filter((item) => item.pluginId === "actions").map((item) => item.id);
  const inClipboard = async () => (await clip.actions({ item: { id: "clip-1", kind: "text", text: "hi" } })).actions.filter((item) => item.id.startsWith("action:")).map((item) => item.id);
  const busy = { code: "state-unreadable" };
  await assert.rejects(actions.list({}), busy);
  await assert.rejects(actions.get({ id: NOTE.id }), busy);
  await assert.rejects(actions.listSchedules({}), busy);
  await assert.rejects(actions.run({ id: COPY.id, input: "" }), busy);
  await assert.rejects(actions.setRevoked({ id: COPY.id, revoked: null }), busy);
  assert.deepEqual([await shortcuts(), await inClipboard(), events], [[], [], []]);
  await assert.rejects(actions.run({ id: NOTE.id }), busy);
  await assert.rejects(actions.setEnabled({ id: NOTE.id, enabled: false }), busy);
  await assert.rejects(actions.save({ doc: { ...NOTE, title: "Other" } }), busy);
  await assert.rejects(actions.remove({ id: NOTE.id }), busy);
  assert.equal(JSON.parse(readFileSync(join(actionsDir, "local~note0001.fuyu-action.json"), "utf8")).title, "Note");
  assert.equal(readFileSync(join(home, "state.json", "inside"), "utf8"), "mine");
  assert.equal(existsSync(join(home, "state.json.bak")) ? read("state.json.bak") : null, copy);
  assert.equal(read("schedules.json"), schedules);

  const aMinuteLater = () => late.splice(0).forEach((run) => run());
  aMinuteLater();
  await assert.rejects(actions.run({ id: NOTE.id }), busy);
  renameSync(join(home, "state.json"), join(home, "elsewhere"));
  writeFileSync(join(home, "state.json"), OFF);
  assert.equal(await until(() => (aMinuteLater(), isOff().catch(() => false))), true);
  assert.deepEqual([await shortcuts(), await inClipboard()], [[`text:${COPY.id}`], [`action:${COPY.id}`]]);
  const runs = await until(async () => {
    const { schedules } = await actions.listSchedules({}).catch(() => ({ schedules: [] }));
    const found = Object.fromEntries(schedules.map((item) => [item.actionId, [item.enabled, item.lastRun?.state ?? null]]));
    return found[COPY.id]?.[1] ? found : null;
  });
  assert.deepEqual(runs, { [NOTE.id]: [false, null], [COPY.id]: [false, "done"] });
  await assert.rejects(actions.run({ id: NOTE.id, surface: "hotkey" }), { code: "unavailable" });
  assert.deepEqual(kept(), []);
});

test("recovering state while secrets are checked does not reopen schedules over an in-flight run", async (t) => {
  const real = globalThis.setTimeout;
  const late = [];
  globalThis.setTimeout = (run, ms, ...args) => (ms === 60_000 ? (late.push(run), real(() => undefined, 0)) : real(run, ms, ...args));
  t.after(() => {
    globalThis.setTimeout = real;
  });
  const due = Date.now() - 5 * 60_000;
  const schedules = JSON.stringify({
    version: 1,
    lastTickAt: due - 60_000,
    schedules: [{ id: "sch_race", actionId: LOOKUP.id, enabled: true, input: "hi", trigger: { kind: "once", runAt: due }, catchUpMissed: true, notifyOnFailure: true, createdAt: 1, updatedAt: 1, lastRun: null }],
  });
  let finishStep;
  let releaseSecretList;
  let stepStarted = false;
  const stepWait = new Promise((resolve) => {
    finishStep = resolve;
  });
  const secretListWait = new Promise((resolve) => {
    releaseSecretList = resolve;
  });
  t.after(() => {
    releaseSecretList();
    finishStep();
  });
  const secretName = secretKey(LOOKUP.id, "token");
  let home;
  const opened = await open(
    { "local~lookup01.fuyu-action.json": JSON.stringify(LOOKUP) },
    {
      prepare: (dataDir) => {
        home = join(dataDir, "actions");
        mkdirSync(home, { recursive: true });
        writeFileSync(join(home, "schedules.json"), schedules);
        mkdirSync(join(home, "state.json"));
      },
      methods: {
        "pluginKernel.secretList": async ({ plugin }) => {
          if (plugin !== "actions") return { names: [] };
          await secretListWait;
          return { names: [secretName] };
        },
        "pluginKernel.secretGet": async () => {
          stepStarted = true;
          await stepWait;
          return { value: "sec-1" };
        },
      },
    },
  );
  await assert.rejects(opened.actions.list({}), { code: "state-unreadable" });
  renameSync(join(home, "state.json"), join(home, "state-held"));
  writeFileSync(
    join(home, "state.json"),
    JSON.stringify({ version: 1, confirmed: { [LOOKUP.id]: { risk: "medium", domains: ["api.example.com"], plugins: [], ai: false, always: true } }, params: {} }),
  );
  for (const run of late.splice(0)) {
    run();
    await sleep(10);
  }
  assert.equal(await until(() => stepStarted), true);
  releaseSecretList();
  await sleep(50);
  finishStep();
  const outcome = await until(async () => {
    const listed = await opened.actions.listSchedules({}).catch(() => ({ schedules: [] }));
    const entry = listed.schedules.find((item) => item.id === "sch_race");
    return entry?.lastRun ? entry : null;
  }, 600);
  assert.equal(outcome?.enabled, false);
  assert.equal(outcome?.lastRun?.state, "done");
  const onDisk = JSON.parse(readFileSync(join(home, "schedules.json"), "utf8")).schedules[0];
  assert.deepEqual([onDisk.enabled, onDisk.lastRun?.state], [false, "done"]);
});

for (const [how, hurt] of [
  ["deleted", (file) => rmSync(file)],
  ["damaged", (file) => writeFileSync(file, "{ half")],
  ["edited", (file) => writeFileSync(file, JSON.stringify({ version: 1, confirmed: {}, params: {}, disabled: { [COPY.id]: true } }))],
]) test(`choices about actions are still saved after their file was ${how} while Fuyu runs`, async () => {
  let file;
  const { actions } = await open(
    { "local~note0001.fuyu-action.json": JSON.stringify(NOTE), "local~copy0001.fuyu-action.json": JSON.stringify(COPY) },
    { prepare: (dataDir) => (file = join(dataDir, "actions", "state.json")) },
  );
  const off = async () => (await actions.list({})).actions.filter((item) => !item.enabled).map((item) => item.id);
  const onDisk = () => Object.keys(JSON.parse(readFileSync(file, "utf8")).disabled).sort();
  await actions.setEnabled({ id: NOTE.id, enabled: false });
  await actions.setEnabled({ id: NOTE.id, enabled: true });
  hurt(file);
  await actions.setEnabled({ id: NOTE.id, enabled: false });
  const wanted = how === "edited" ? [COPY.id, NOTE.id] : [NOTE.id];
  assert.deepEqual([onDisk(), (await off()).sort()], [wanted, wanted]);
  await actions.setEnabled({ id: NOTE.id, enabled: true });
  assert.deepEqual(onDisk(), wanted.filter((id) => id !== NOTE.id));
});
