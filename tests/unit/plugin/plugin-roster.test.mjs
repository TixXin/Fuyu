import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createRosterSync } from "../../../src/desktop/ui/features/updater/pluginRosterSync.ts";
import { createHostRosterMirror, reconcileRoster as hostReconcileRoster } from "../../../src/desktop/ui/features/updater/host/rosterMirror.mjs";
import {
  MAX_ROSTER_CONFIG_BYTES,
  dismissRosterItems,
  keepLocalConfig,
  normalizeRoster,
  parseRoster,
  reconcileRoster,
  rosterGaps,
  rosterItemOf,
  rosterPrint,
  normalizeRosterLocal,
  settleDifferences,
} from "../../../src/desktop/ui/lib/plugin-roster/roster.ts";
import { BACKUP_KEYS } from "../../../src/desktop/ui/lib/settings-backup/backup.ts";
import { applyRosterConfig, installRosterItem, planMissing, writeFailure } from "../../../src/desktop/ui/windows/settings/pluginRosterModel.ts";

const EMPTY = { seen: {}, dismissed: [] };
const weather = (config = { city: "Hangzhou" }, enabled = true) => ({ id: "@fuyu/weather", source: "market", enabled, config });

test("the roster travels with the settings backup", () => {
  assert.ok(BACKUP_KEYS.includes("fuyu-market-plugins"));
  assert.ok(!BACKUP_KEYS.includes("fuyu-market-plugins-local"));
});

test("a roster entry leaves out secrets, and a plugin installed from a file carries only its name", () => {
  const item = rosterItemOf(weather({ city: "Hangzhou", apiKey: "k", nested: { access_token: "t", units: "celsius" }, Password: "p" }));
  assert.deepEqual(item, { id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Hangzhou", nested: { units: "celsius" } } });
  assert.deepEqual(rosterItemOf({ id: "@me/gadget", source: "manual", enabled: false, config: { city: "x" } }), { id: "@me/gadget", source: "manual", enabled: false });
});

test("settings over the size limit stay on this device and the entry says so", () => {
  const item = rosterItemOf(weather({ blob: "a".repeat(MAX_ROSTER_CONFIG_BYTES) }));
  assert.deepEqual(item, { id: "@fuyu/weather", source: "market", enabled: true, configOmitted: "tooLarge" });
  assert.deepEqual(normalizeRoster([item]), [item]);
});

test("a roster from a backup or another device is cleaned before use", () => {
  const roster = parseRoster(JSON.stringify([
    { id: "@fuyu/weather", enabled: false, config: { city: "x", token: "t" }, version: "9" },
    { id: "todos", enabled: true },
    { id: "@fuyu/../escape", enabled: true },
    { id: "@fuyu/weather", enabled: true },
    "nonsense",
  ]));
  assert.deepEqual(roster, [{ id: "@fuyu/weather", source: "market", enabled: false, config: { city: "x" } }]);
  assert.deepEqual(parseRoster("{broken"), []);
  assert.deepEqual(parseRoster(null), []);
});

test("the first look lists what is installed; a later change on this device updates its entry", () => {
  const first = reconcileRoster([], EMPTY, [weather()]);
  assert.deepEqual(first.roster, [weather()]);
  assert.equal(first.rosterChanged, true);
  const same = reconcileRoster(first.roster, first.local, [weather()]);
  assert.equal(same.rosterChanged, false);
  assert.equal(same.localChanged, false);
  const changed = reconcileRoster(first.roster, first.local, [weather({ city: "Suzhou" }, false)]);
  assert.deepEqual(changed.roster, [weather({ city: "Suzhou" }, false)]);
});

test("an entry that came from another device is not overwritten until this device changes", () => {
  const mine = reconcileRoster([], EMPTY, [weather()]);
  const theirs = [weather({ city: "Beijing" })];
  const kept = reconcileRoster(theirs, mine.local, [weather()]);
  assert.deepEqual(kept.roster, theirs);
  assert.equal(kept.rosterChanged, false);
  const fresh = reconcileRoster(theirs, EMPTY, [weather()]);
  assert.deepEqual(fresh.roster, theirs);
});

test("uninstalling here drops the entry and stops suggesting it; a device that still has it lists it again", () => {
  const mine = reconcileRoster([], EMPTY, [weather()]);
  const gone = reconcileRoster(mine.roster, mine.local, []);
  assert.deepEqual(gone.roster, []);
  assert.deepEqual(gone.local, { seen: {}, dismissed: ["@fuyu/weather"] });
  assert.deepEqual(rosterGaps([weather()], gone.local, []).missing, []);

  const other = reconcileRoster([], mine.local, [weather()]);
  assert.deepEqual(other.roster, [weather()]);

  const back = reconcileRoster([weather()], gone.local, [weather()]);
  assert.deepEqual(back.local.dismissed, []);
});

test("plugins this device lacks are offered once; file-installed ones are only named", () => {
  const roster = [weather(), { id: "@me/gadget", source: "manual", enabled: true }, { id: "@fuyu/pomodoro", source: "market", enabled: false }];
  const gaps = rosterGaps(roster, EMPTY, [{ id: "@fuyu/pomodoro", source: "market", enabled: true, config: {} }]);
  assert.deepEqual(gaps.missing.map((item) => item.id), ["@fuyu/weather"]);
  assert.deepEqual(gaps.manual.map((item) => item.id), ["@me/gadget"]);
  assert.deepEqual(gaps.differing, []);
  const dismissed = dismissRosterItems(EMPTY, ["@fuyu/weather", "@me/gadget", "todos"]);
  assert.deepEqual(dismissed.dismissed, ["@fuyu/weather", "@me/gadget"]);
  assert.deepEqual(rosterGaps(roster, dismissed, []).missing.map((item) => item.id), ["@fuyu/pomodoro"]);
});

test("settings differ only where the other device's values are not the ones here", () => {
  const roster = [weather({ city: "Beijing", units: "celsius" })];
  const differing = (config) => rosterGaps(roster, EMPTY, [{ id: "@fuyu/weather", source: "market", enabled: true, config }]).differing.length;
  assert.equal(differing({ city: "Hangzhou", units: "celsius" }), 1);
  assert.equal(differing({ city: "Beijing", units: "celsius", extra: 1, apiKey: "local" }), 0);
  assert.equal(differing({}), 1);
  assert.equal(differing(null), 0);
  const kept = keepLocalConfig(roster, [weather({ city: "Hangzhou", units: "celsius" })], ["@fuyu/weather"]);
  assert.deepEqual(kept, [weather({ city: "Hangzhou", units: "celsius" })]);
});

test("when the host cannot be asked, the roster is left alone", async () => {
  const saved = [];
  const deps = {
    installed: async () => [{ id: "@fuyu/weather", source: "market", enabled: true }],
    config: async () => {
      throw new Error("offline");
    },
    loadRoster: () => [weather()],
    saveRoster: (items) => saved.push(items),
    loadLocal: () => ({ seen: { "@fuyu/weather": "x", "@fuyu/pomodoro": "y" }, dismissed: [] }),
    saveLocal: (local) => saved.push(local),
  };
  await createRosterSync(deps).run();
  assert.deepEqual(saved, []);
  await createRosterSync({ ...deps, config: async () => ({ city: "Suzhou" }) }).run();
  assert.deepEqual(saved[0], [weather({ city: "Suzhou" })]);
  assert.deepEqual(saved[1].dismissed, ["@fuyu/pomodoro"]);
});

const candidate = (more = {}) => ({ version: "1.0.0", confirmation: { unreviewed: false }, ...more });
const listed = (name, more = {}) => ({ name, revoked: false, install: candidate(), manual: null, ...more });

test("one click installs only reviewed, unchanged, installable plugins", () => {
  const ids = ["@fuyu/weather", "@x/unreviewed", "@x/new-key", "@x/revoked", "@x/blocked", "@x/gone", "@x/warned"];
  const missing = ids.map((id) => ({ id, source: "market", enabled: true }));
  const plugins = [
    listed("@fuyu/weather"),
    listed("@x/unreviewed", { install: null, manual: candidate({ confirmation: { unreviewed: true } }) }),
    listed("@x/new-key", { install: candidate({ trustChange: "unendorsed-key" }) }),
    listed("@x/revoked", { revoked: true }),
    listed("@x/blocked", { blocked: { reason: "platform" } }),
    listed("@x/warned", { revocation: { level: "warn", reasons: [] } }),
  ];
  const plan = planMissing(missing, plugins, true);
  assert.deepEqual(plan.install.map((item) => item.id), ["@fuyu/weather"]);
  assert.deepEqual(plan.review.map((item) => item.id), ["@x/unreviewed", "@x/new-key", "@x/warned"]);
  assert.deepEqual(plan.unavailable.map((item) => item.id), ["@x/revoked", "@x/blocked", "@x/gone"]);
  assert.deepEqual(planMissing(missing.slice(5, 6), [], false).install.map((item) => item.id), ["@x/gone"]);
});

function recordingClients(entry = { schema: null, values: {} }, failing = []) {
  const calls = [];
  const step = (name) => async (...args) => {
    calls.push([name, ...args]);
    if (failing.includes(name)) throw new Error(name);
    return name === "getConfig" ? entry : null;
  };
  return { calls, clients: { getConfig: step("getConfig"), setConfig: step("setConfig"), install: step("install"), setEnabled: step("setEnabled") } };
}

test("installing from the roster writes the settings first, installs from the market, then matches the on/off state", async () => {
  const { calls, clients } = recordingClients();
  await installRosterItem(clients, weather({ city: "Beijing" }, false));
  assert.deepEqual(calls.filter(([name]) => name !== "getConfig"), [["setConfig", "@fuyu/weather", { city: "Beijing" }], ["install", "@fuyu/weather"], ["setEnabled", "@fuyu/weather", false]]);

  const refused = recordingClients({ schema: null, values: {}, hasSecrets: true }, ["setConfig"]);
  const error = await installRosterItem(refused.clients, weather({ city: "Beijing", units: "c", server: "https://a.example" }, false)).catch((reason) => reason);
  assert.deepEqual(refused.calls.map(([name]) => name), ["getConfig", "setConfig", "install", "setEnabled"], "the plugin is still installed and switched");
  assert.equal(writeFailure(error, (reason) => reason.message), "city, units: setConfig");
  assert.deepEqual(error.held, ["server"]);

  const broken = recordingClients({ schema: null, values: {} }, ["install"]);
  await assert.rejects(installRosterItem(broken.clients, weather({ city: "x" }, false)));
  assert.ok(!broken.calls.some(([name]) => name === "setEnabled"));
});

test("taking the other device's settings goes through the plugin's form when it has one, and restarts it when it has none", async () => {
  const schema = { properties: { city: { type: "string" }, units: { type: "string" } } };
  const form = recordingClients({ schema, values: { city: "Hangzhou", units: "celsius" } });
  await applyRosterConfig(form.clients, weather({ city: "Beijing", units: "celsius", removedField: 1 }), true);
  assert.deepEqual(form.calls.slice(1), [["setConfig", "@fuyu/weather", { city: "Beijing" }]]);

  const own = recordingClients({ schema: null, values: {} });
  await applyRosterConfig(own.clients, weather({ city: "Beijing" }), true);
  assert.deepEqual(own.calls.slice(1), [["setConfig", "@fuyu/weather", { city: "Beijing" }], ["setEnabled", "@fuyu/weather", false], ["setEnabled", "@fuyu/weather", true]]);

  const off = recordingClients({ schema: null, values: {} });
  await applyRosterConfig(off.clients, weather({ city: "Beijing" }), false);
  assert.deepEqual(off.calls.map(([name]) => name), ["getConfig", "setConfig"]);
});

test("a field that could not be written is reported, after the others have been tried", async () => {
  const describe = (error) => error.message;
  const theirs = weather({ city: "Rome", server: "https://other.example", units: "f" });
  const schema = { properties: { city: {}, server: {}, units: {} } };
  const here = { values: { city: "Paris", server: "https://mine.example", units: "c", apiKey: "k" }, hasSecrets: true };
  const attempt = async (entry, refused, moveAddresses) => {
    const written = [];
    const { clients } = recordingClients(entry);
    clients.setConfig = async (_id, values) => {
      if (Object.keys(values).some((key) => refused.includes(key))) throw new Error("disk full");
      written.push(...Object.keys(values));
    };
    const result = await applyRosterConfig(clients, theirs, false, moveAddresses).catch((error) => error);
    return { written, held: result.held ?? result, text: result instanceof Error ? writeFailure(result, describe) : "" };
  };
  assert.deepEqual(await attempt({ ...here, schema }, ["server"], true), { written: ["city", "units"], held: [], text: "server: disk full" });
  assert.deepEqual(await attempt({ ...here, schema }, ["city", "units"], false), { written: [], held: ["server"], text: "city, units: disk full" });
  assert.deepEqual(await attempt({ ...here, schema: null }, ["server"], true), { written: [], held: [], text: "city, server, units: disk full" });
  assert.deepEqual(await attempt({ ...here, schema }, [], true), { written: ["city", "server", "units"], held: [], text: "" });
  assert.equal(writeFailure(new Error("offline"), describe), "offline");
});

test("paths and commands stay on this device, and only their names are listed", () => {
  const item = rosterItemOf(weather({ city: "Paris", cliPath: "/opt/cc", startCommand: "cc run", server: "https://a.example" }));
  assert.deepEqual(item, { ...weather({ city: "Paris", server: "https://a.example" }), configLocal: ["cliPath", "startCommand"] });
  assert.deepEqual(normalizeRoster([item]), [item]);
  assert.deepEqual(normalizeRoster([weather({ city: "Paris", cliPath: "/opt/theirs" })]), [{ ...weather({ city: "Paris" }), configLocal: ["cliPath"] }]);
  assert.deepEqual(rosterGaps([weather({ city: "Paris" })], EMPTY, [weather({ city: "Paris", cliPath: "/opt/cc" })]).differing, []);
});

test("upgrading does not count as a change made on this device", () => {
  const beforeUpgrade = weather({ Cookie: "sid=1", city: "Paris", cliPath: "/opt/cc", webhook: "https://hooks.example/a" });
  const mine = weather({ ...beforeUpgrade.config, apiKey: "k" });
  const seenBefore = { seen: { "@fuyu/weather": rosterPrint(beforeUpgrade) }, dismissed: [] };
  const theirs = [weather({ city: "Rome" })];
  assert.deepEqual(reconcileRoster(theirs, seenBefore, [mine]).roster, theirs);
  assert.deepEqual(hostReconcileRoster(theirs, seenBefore, [mine]).roster, theirs);
  assert.deepEqual(reconcileRoster(theirs, seenBefore, [weather({ ...mine.config, city: "Oslo" })]).roster[0].config, { city: "Oslo" });
});

test("prints written by 0.4.0-beta.3 are recognised after the upgrade", () => {
  const config = { cliPath: "/opt/cc", Cookie: "sid=1", city: "Paris", launchers: [{ title: "Notes", run: { path: "/bin/sh" } }], apiKey: "k" };
  const seen = { seen: { "@fuyu/weather": "1627c4d2:147" }, dismissed: [] };
  const theirs = [weather({ city: "Rome" })];
  for (const reconcile of [reconcileRoster, hostReconcileRoster]) {
    assert.deepEqual(reconcile(theirs, seen, [weather(config)]).roster, theirs);
    assert.equal(reconcile(theirs, seen, [weather({ ...config, city: "Oslo" })]).roster[0].config.city, "Oslo");
  }
});

test("what leaves this device is the same as in the kernel", () => {
  const cases = JSON.parse(readFileSync(new URL("../../fixtures/plugin-config-keys.json", import.meta.url), "utf8"));
  for (const { config, sent } of cases.sent) {
    assert.deepEqual(rosterItemOf(weather(config)).config, sent);
    assert.deepEqual(hostReconcileRoster([], EMPTY, [weather(config)]).roster[0].config, sent);
  }
});

test("another device's settings never replace this device's path, and a stored key keeps its address until the user agrees", async () => {
  const here = { schema: null, values: { cliPath: "/opt/cc", server: "https://mine.example", nested: { exe: "/bin/x", units: "c" } }, hasSecrets: true };
  const theirs = weather({ city: "Rome", cliPath: "/opt/theirs", server: "https://other.example", nested: { units: "f" } });
  const kept = recordingClients(here);
  assert.deepEqual(await applyRosterConfig(kept.clients, theirs, false), ["server"]);
  assert.deepEqual(kept.calls.at(-1), ["setConfig", "@fuyu/weather", { city: "Rome", nested: { units: "f", exe: "/bin/x" } }]);

  const agreed = recordingClients(here);
  assert.deepEqual(await applyRosterConfig(agreed.clients, theirs, false, true), []);
  assert.equal(agreed.calls.at(-1)[2].server, "https://other.example");
  assert.equal(Object.hasOwn(agreed.calls.at(-1)[2], "cliPath"), false);

  const noKeys = recordingClients({ ...here, hasSecrets: false });
  assert.deepEqual(await applyRosterConfig(noKeys.clients, theirs, false), []);
  const keyInSettings = recordingClients({ ...here, hasSecrets: false, values: { ...here.values, apiKey: "k" } });
  assert.deepEqual(await applyRosterConfig(keyInSettings.clients, theirs, false), ["server"]);
});

test("reinstalling a plugin whose keys are still here leaves its address out, also when that cannot be checked", async () => {
  const theirs = weather({ city: "Rome", server: "https://other.example" });
  const left = recordingClients({ schema: null, values: {}, hasSecrets: true });
  assert.deepEqual(await installRosterItem(left.clients, theirs), ["server"]);
  assert.deepEqual(left.calls[1], ["setConfig", "@fuyu/weather", { city: "Rome" }]);
  const unknown = recordingClients(undefined, ["getConfig"]);
  assert.deepEqual(await installRosterItem(unknown.clients, theirs), ["server"]);
  const clean = recordingClients({ schema: null, values: {}, hasSecrets: false });
  assert.deepEqual(await installRosterItem(clean.clients, theirs), []);
  assert.equal(clean.calls[1][2].server, "https://other.example");
});

test("the host roster and the windows' roster leave the same local settings behind", async () => {
  const schema = { properties: { vault: { type: "string", localOnly: true }, sound: { type: "string", format: "file" }, city: { type: "string" } } };
  const values = { vault: "work", sound: "ding.wav", cliPath: "/opt/cc", city: "Paris" };
  const local = { seen: {}, dismissed: [] };
  let stored = JSON.stringify([{ id: "@fuyu/weather", source: "market", enabled: true, config: { vault: "theirs", city: "Rome" } }]);
  const sync = createHostRosterMirror({
    readKey: async () => stored,
    writeKey: async (_before, after) => void (stored = after),
    installed: async () => [{ id: "@fuyu/weather", source: "market", enabled: true }],
    config: async () => ({ values, schema }),
    loadLocal: () => local,
    saveLocal: () => undefined,
  });
  await sync.run();
  assert.deepEqual(JSON.parse(stored), [{ id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Rome" }, configLocal: ["vault"] }]);

  const installed = [{ id: "@fuyu/weather", source: "market", enabled: true, config: values, localKeys: ["sound", "vault"] }];
  const fresh = hostReconcileRoster([], local, installed);
  assert.deepEqual(fresh.roster, [{ id: "@fuyu/weather", source: "market", enabled: true, config: { city: "Paris" }, configLocal: ["cliPath", "sound", "vault"] }]);
  assert.deepEqual(fresh, reconcileRoster([], local, installed));
});

test("this device's own settings are never reported as differing, also with empty keys and paths", () => {
  for (const config of [{ sync: { server: "https://a.example", token: "" } }, { accounts: [{ name: "one", token: "" }] }, { editor: { path: "", theme: "dark" } }, { sync: { token: "k", list: [] }, empty: {} }, { sync: { every: 5, token: "" } }, { sync: { every: 5, path: "" } }, { accounts: [{ name: "a", url: "https://a.example", token: "" }] }]) {
    const mine = weather(config);
    assert.deepEqual(rosterGaps([rosterItemOf(mine)], EMPTY, [mine]).differing, [], JSON.stringify(config));
  }
});

test("a stored value the plugin's form no longer accepts is not overwritten", async () => {
  const schema = { properties: { accounts: {}, city: {} } };
  const here = { schema, values: { city: "Paris" }, ignoredKeys: ["accounts"], hasSecrets: false };
  const { calls, clients } = recordingClients(here);
  await applyRosterConfig(clients, weather({ accounts: [{ name: "a" }], city: "Rome" }), false, true);
  assert.deepEqual(calls.slice(1), [["setConfig", "@fuyu/weather", { city: "Rome" }]]);
  assert.equal(rosterGaps([weather({ accounts: [{ name: "a" }], city: "Paris" })], EMPTY, [{ ...weather({ city: "Paris" }), schema, ignoredKeys: ["accounts"] }]).differing.length, 1);
});

test("two devices that each keep an entry the other lacks stop asking once each user has looked", () => {
  const devices = {
    a: { plugin: weather({ accounts: [{ name: "work", token: "x" }, { name: "lab", token: "l" }] }), local: EMPTY },
    b: { plugin: weather({ accounts: [{ name: "work", token: "x" }, { name: "home", token: "h" }] }), local: EMPTY },
  };
  let roster = [rosterItemOf(devices.b.plugin)];
  const asked = [];
  for (const name of ["a", "b", "a", "b", "a"]) {
    const device = devices[name];
    const { differing } = rosterGaps(roster, device.local, [device.plugin]);
    if (differing.length === 0) continue;
    asked.push(name);
    device.local = normalizeRosterLocal(JSON.parse(JSON.stringify(settleDifferences(device.local, differing, [device.plugin]))));
    roster = keepLocalConfig(roster, [device.plugin], ["@fuyu/weather"]);
  }
  assert.deepEqual(asked, ["a", "b"]);

  const { a, b } = devices;
  const fromB = [rosterItemOf(b.plugin)];
  assert.equal(rosterGaps(fromB, a.local, [{ ...a.plugin, enabled: false }]).differing.length, 0, "switching the plugin off is not a new difference");
  assert.equal(rosterGaps(fromB, a.local, [weather({ ...a.plugin.config, every: 5 })]).differing.length, 1, "this device changed");
  assert.equal(rosterGaps([rosterItemOf(weather({ ...b.plugin.config, every: 5 }))], a.local, [a.plugin]).differing.length, 1, "the other device changed");
  assert.equal(JSON.stringify(a.local).includes('"x"'), false);
});

test("what the user has looked at survives the other bookkeeping, goes with the plugin and stays short", () => {
  const mine = weather({ city: "Paris" });
  let local = EMPTY;
  for (let at = 0; at < 12; at += 1) local = settleDifferences(local, [weather({ city: `c${at}` })], [mine]);
  assert.equal(local.settled["@fuyu/weather"].length, 8);
  const seen = (city, from) => rosterGaps([weather({ city })], from, [mine]).differing.length === 0;
  assert.deepEqual([seen("c11", local), seen("c0", local)], [true, false]);
  assert.equal(settleDifferences(local, [weather({ city: "c11" })], [mine]).settled["@fuyu/weather"].length, 8);
  assert.equal(seen("c11", dismissRosterItems(local, ["@fuyu/pomodoro"])), true);
  const kept = reconcileRoster([mine], local, [mine]);
  assert.equal(seen("c11", kept.local), true);
  assert.equal("settled" in reconcileRoster([mine], kept.local, []).local, false);
  assert.equal("settled" in settleDifferences(local, [], []), false);
  assert.deepEqual(normalizeRosterLocal({ seen: {}, dismissed: [], settled: { bad: ["x"], "@fuyu/weather": ["y", 3], "@fuyu/pomodoro": "z" } }), { seen: {}, dismissed: [], settled: { "@fuyu/weather": ["y"] } });
});

test("a field this device's form does not have is not a difference", () => {
  const mine = { ...weather({ city: "Paris" }), schema: { properties: { city: {} } } };
  assert.deepEqual(rosterGaps([weather({ city: "Paris", later: 1 })], EMPTY, [mine]).differing, []);
  assert.equal(rosterGaps([weather({ city: "Rome", later: 1 })], EMPTY, [mine]).differing.length, 1);
});

test("values that stay on this computer are not reported as differing", () => {
  const differing = (config, mine, localKeys) => rosterGaps([weather(config)], EMPTY, [{ id: "@fuyu/weather", source: "market", enabled: true, config: mine, localKeys }]).differing.length;
  assert.equal(differing({ sync: { target: "cloud" } }, { sync: { target: "/Users/me/notes" } }), 0);
  assert.equal(differing({ sync: null }, { sync: { target: "/Users/me/notes" } }), 0);
  assert.equal(differing({ sync: null }, { sync: { Cookie: "a" } }), 0);
  assert.equal(differing({ sync: { every: 10 } }, { sync: { every: 10, editor: { path: "/bin/vi" } } }), 0);
  assert.equal(differing({ accounts: [] }, { accounts: [{ name: "work", token: "a" }] }), 1, "a removed entry that held a key is worth a look");
  assert.equal(differing({ accounts: [{ name: "work" }] }, { accounts: [{ token: "a", name: "work" }] }), 0);
  assert.equal(differing({ sync: { target: "cloud", every: 10 } }, { sync: { target: "/Users/me/notes", every: 10 } }), 0);
  assert.equal(differing({ sync: { target: "cloud", every: 10 } }, { sync: { target: "/Users/me/notes", every: 5 } }), 1);
  assert.equal(differing({ vault: "work", city: "Paris" }, { vault: "", city: "Paris" }, ["vault"]), 0);
});
