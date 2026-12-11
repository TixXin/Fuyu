import assert from "node:assert/strict";
import { test } from "node:test";
import * as services from "@fuyu/plugin-services";

const definitions = Object.values(services).filter((value) => services.isServiceDefinition(value));

test("SERVICES names every built-in service the package defines, with its version", () => {
  assert.deepEqual([...services.SERVICES, ...services.EXPERIMENTAL_SERVICES].sort(), definitions.map((definition) => definition.name).sort());
  assert.ok(services.SERVICES.includes("timers/v1"));
  assert.ok(services.SERVICES.includes("translator/v1"));
  assert.ok(services.SERVICES.includes("ai/v1"));
  assert.ok(services.SERVICES.includes("ask/v1"));
  assert.ok(services.SERVICES.includes("text-actions/v1"));
  assert.ok(services.SERVICES.includes("reminders/v1"));
  assert.ok(services.SERVICES.includes("calendar/v1"));
  assert.ok(services.SERVICES.includes("file-shelf/v1"));
  assert.ok(services.SERVICES.includes("screenshot.actions/v1"));
  assert.ok(services.SERVICES.includes("secrets/v1"));
  assert.ok(services.SERVICES.includes("media/v1"));
  assert.ok(services.SERVICES.includes("clipboard/v1"));
  assert.ok(services.SERVICES.includes("agents/v1"));
  assert.ok(services.SERVICES.includes("agents.control/v1"));
  assert.ok(services.SERVICES.includes("agents.transcript/v1"));
  assert.ok(services.SERVICES.includes("approvals/v1"));
  assert.ok(services.SERVICES.includes("fuyu.countdown/v1"));
  assert.ok(services.SERVICES.includes("fuyu.pomodoro/v1"));
  assert.ok(services.SERVICES.includes("fuyu.stock/v1"));
  assert.ok(services.SERVICES.includes("fuyu.weather/v1"));
  assert.ok(services.SERVICES.includes("fuyu.world-clock/v1"));
  assert.ok(services.SERVICES.includes("system-control/v1"));
  assert.ok(services.SERVICES.includes("appearance/v1"));
  assert.deepEqual(Object.keys(services.appearanceV1.methods).sort(), ["get", "report"]);
  assert.deepEqual(Object.keys(services.systemControlV1.events), ["changed"]);
  for (const name of services.SERVICES) assert.match(name, services.SERVICE_NAME);
  assert.ok(Object.isFrozen(services.SERVICES));
});

test("system-context/v1 is a stable service in the official list, and no service is experimental now", () => {
  assert.equal(services.systemContextV1.name, "system-context/v1");
  assert.deepEqual(Object.keys(services.systemContextV1.events).sort(), [...services.SYSTEM_CONTEXT_EVENTS].sort());
  assert.ok(services.SERVICES.includes("system-context/v1"), "it graduated on 2026-12-04");
  assert.deepEqual(services.EXPERIMENTAL_SERVICES, []);
});

test("accounts/v1 is a stable service, has no events and gives sign-in the time a person needs", () => {
  assert.equal(services.accountsV1.name, "accounts/v1");
  assert.deepEqual(Object.keys(services.accountsV1.methods).sort(), ["request", "signIn", "signOut", "status"]);
  assert.deepEqual(services.accountsV1.events, {}, "no events, so one plugin never hears about another's sign-in");
  assert.ok(services.accountsV1.methods.signIn.timeoutMs >= services.SIGN_IN_TIMEOUT_SECONDS * 1000);
  assert.ok(!services.EXPERIMENTAL_SERVICES.includes("accounts/v1") && services.SERVICES.includes("accounts/v1"), "it graduated on 2026-12-03");
});
