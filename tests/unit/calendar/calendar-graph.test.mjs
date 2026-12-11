import assert from "node:assert/strict";
import test from "node:test";
import { serviceSources } from "../../../src/desktop/ui/features/calendar/host/index.mjs";
import { CALENDAR_PRESETS, presetOf } from "../../../src/desktop/ui/features/calendar/presets.ts";
import { needsReauth, sourceHealth } from "../../../src/desktop/ui/features/calendar/syncStatus.ts";

const graph = { id: "cal-g", kind: "microsoftGraph" };
const snapshot = (code, synced = {}) => ({ problems: code ? [{ sourceId: "cal-g", message: { code, message: "x" } }] : [], synced });

test("the Microsoft sign-in is its own service and keeps the Outlook subscription link", () => {
  assert.equal(presetOf("microsoft").kind, "microsoftGraph");
  assert.equal(presetOf("outlook").kind, "ics");
  assert.equal(CALENDAR_PRESETS.filter((preset) => preset.kind === "microsoftGraph").length, 1);
});

test("only an expired Microsoft sign-in asks to sign in again", () => {
  assert.equal(needsReauth(graph, snapshot("calendar.graphReauth")), true);
  assert.equal(needsReauth(graph, snapshot("calendar.unreachable")), false);
  assert.equal(needsReauth(graph, snapshot("calendar.syncing")), false);
  assert.equal(needsReauth(graph, snapshot(null, { "cal-g": 5 })), false);
  assert.equal(needsReauth(graph, null), false);
  assert.equal(needsReauth({ id: "cal-g", kind: "caldav" }, snapshot("calendar.graphReauth")), false);
});

test("an expired or refused Microsoft sign-in is shown as a sign-in problem", () => {
  assert.equal(sourceHealth(snapshot("calendar.graphReauth"), "cal-g").status, "authFailed");
  assert.equal(sourceHealth(snapshot("calendar.graphConsentRequired"), "cal-g").status, "authFailed");
  assert.equal(sourceHealth(snapshot("calendar.graphNotConfigured"), "cal-g").status, "configError");
});

test("the host lists a Microsoft account as such", () => {
  const listed = serviceSources([{ id: "cal-g", kind: "microsoftGraph", name: "Work", host: "graph.microsoft.com", username: "ann@outlook.com" }]);
  assert.deepEqual(listed, { sources: [{ id: "cal-g", kind: "microsoftGraph", name: "Work", host: "graph.microsoft.com" }] });
});
