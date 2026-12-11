import assert from "node:assert/strict";
import test from "node:test";
import { desktopErrorKey, mainAction, nodeAt, nodeLabel, readShot, readSnapshot, readStatus, readStop, readWindows, tierOf, windowName } from "../../../src/mobile/src/core/desktopView.ts";
import { BUILTINS } from "../../../src/mobile/src/core/surfaces.ts";
import { desktopEn } from "../../../src/mobile/src/i18n/desktopEn.ts";
import { desktopZh } from "../../../src/mobile/src/i18n/desktopZh.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { auditName } from "../../../src/mobile/src/ui/computer/auditName.ts";

const SNAPSHOT = {
  generationId: "g2",
  windowId: 7,
  takenAt: 10,
  truncated: false,
  nodes: [
    { ref: "@1", role: "group", name: "Keys", box: { x: 0, y: 0.3, w: 1, h: 0.7 }, actions: ["focus"], enabled: true },
    { ref: "@2", role: "button", name: "7", box: { x: 0.05, y: 0.5, w: 0.2, h: 0.1 }, actions: ["press", "focus"], enabled: true },
    { ref: "@3", role: "button", name: "", value: "AC", box: { x: 0.05, y: 0.5, w: 0.25, h: 0.12 }, actions: ["press"], enabled: false },
    { ref: "@4", role: "textField", name: "", box: null, actions: ["setValue", "drag"], enabled: true },
    { ref: "@5", role: "image", name: "logo", box: { x: 0, y: 0, w: 0.1, h: 0.1 }, actions: ["keyCombo"], enabled: true },
    { ref: 9, role: "button" },
  ],
};

test("the desktop view reads only well-formed windows, snapshots and captures", () => {
  assert.deepEqual(readWindows({ windows: [{ windowId: 7, app: "Calculator", title: "", focused: true, width: 200, height: 400 }, { windowId: "x" }, null] }), [
    { windowId: 7, app: "Calculator", title: "", focused: true, minimized: false, restricted: false, width: 200, height: 400 },
  ]);
  assert.equal(windowName(readWindows({ windows: [{ windowId: 7, app: "Calculator", title: " " }] })[0]), "Calculator");

  const snap = readSnapshot(SNAPSHOT);
  assert.deepEqual(snap.nodes.map((node) => node.ref), ["@1", "@2", "@3", "@4"]);
  assert.deepEqual(snap.nodes[3].actions, ["setValue"]);
  assert.equal(readSnapshot({ ...SNAPSHOT, generationId: "" }), null);
  assert.equal(readSnapshot({ ...SNAPSHOT, nodes: [{ ...SNAPSHOT.nodes[1], box: { x: 0, y: 0, w: 0, h: 1 } }] }).nodes[0].box, null);

  assert.equal(readShot({ windowId: 7, mime: "image/jpeg", width: 480, height: 960, bytes: 3, data: "AAAA", at: 1 }).uri, "data:image/jpeg;base64,AAAA");
  assert.equal(readShot({ windowId: 7, mime: "text/html", width: 480, height: 960, data: "AAAA" }), null);
  assert.equal(readShot({ windowId: 7, mime: "image/jpeg", width: 0, height: 960, data: "AAAA" }), null);

  assert.deepEqual(readStatus(null), { available: false, canAct: false, stoppedUntil: 0 });
  assert.deepEqual(readStatus({ available: true, canAct: true, stoppedMs: 5 }, 1000), { available: true, canAct: true, stoppedUntil: 1005 }, "the computer's remaining time becomes a deadline on the phone's own clock");
  assert.deepEqual(readStatus({ available: true, canAct: true, stoppedMs: 0 }, 1000), { available: true, canAct: true, stoppedUntil: 0 });
  assert.equal(readStop({ stopped: true, stoppedMs: 30_000 }, 1000), 31_000);
});

test("a tap picks the smallest element under the finger", () => {
  const { nodes } = readSnapshot(SNAPSHOT);
  assert.equal(nodeAt(nodes, 0.1, 0.55).ref, "@2", "the button beats the larger control around it");
  assert.equal(nodeAt(nodes, 0.27, 0.6).ref, "@3", "a greyed-out control is picked over the group it sits in");
  assert.equal(nodeAt(nodes, 0.9, 0.9).ref, "@1");
  assert.equal(nodeAt(nodes, 0.5, 0.1), null);
  assert.equal(nodeLabel(nodes[2]), "AC");
  assert.equal(nodeLabel(nodes[3]), "textField");
  assert.equal(mainAction(nodes[1]), "press");
  assert.equal(mainAction(nodes[3]), "setValue");
  assert.equal(mainAction(nodes[0]), "focus");
});

test("the tier drops from control to view only, locked or stopped", () => {
  const now = 1000;
  assert.equal(tierOf(null, null, now), "off");
  assert.equal(tierOf({ available: false, canAct: false, stoppedUntil: 0 }, null, now), "off");
  assert.equal(tierOf({ available: true, canAct: true, stoppedUntil: 0 }, null, now), "control");
  assert.equal(tierOf({ available: true, canAct: false, stoppedUntil: 0 }, null, now), "view");
  assert.equal(tierOf({ available: true, canAct: true, stoppedUntil: 2000 }, null, now), "stopped");
  assert.equal(tierOf({ available: true, canAct: true, stoppedUntil: 500 }, null, now), "control", "a stop runs out");
  assert.equal(tierOf({ available: true, canAct: true, stoppedUntil: 0 }, "SCREEN_LOCKED", now), "locked");
});

test("every gateway refusal has its own line in both languages", () => {
  const codes = ["STALE_REF", "SCREEN_LOCKED", "RESTRICTED_APP", "WINDOW_GONE", "COMPUTER_NOT_GRANTED", "OS_NOT_ALLOWED", "STOPPED", "TOO_LARGE", "UNSUPPORTED", "UNAVAILABLE", "NOT_GRANTED", "RATE_LIMITED"];
  const keys = codes.map(desktopErrorKey);
  assert.equal(new Set(keys).size, codes.length);
  assert.equal(desktopErrorKey("SOMETHING_NEW"), "dvFailed");
  for (const key of [...keys, "dvFailed"]) {
    assert.ok(zh[key] && en[key], key);
    assert.notEqual(zh[key], en[key], key);
  }
  assert.deepEqual(Object.keys(desktopEn).sort(), Object.keys(desktopZh).sort());
  assert.deepEqual(BUILTINS.desktop, { plugin: "builtin:desktop", surface: "desktop" });
  const t = (key) => zh[key];
  assert.equal(auditName({ at: 1, device: "p", plugin: "builtin:desktop", level: "control", method: "act", outcome: "succeeded" }, t), "桌面视图 · 点选控件");
  assert.equal(auditName({ at: 1, device: "p", plugin: "builtin:desktop", level: "control", method: "stop", outcome: "succeeded" }, t), "桌面视图 · 急停");
});
