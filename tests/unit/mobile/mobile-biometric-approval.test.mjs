import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import {
  BIOMETRIC_GRACE_MS,
  createBiometricGrace,
  needsBiometricCheck,
  toggleBiometricSetting,
  wrapDecideWithBiometric,
} from "../../../src/mobile/src/ui/approvals/biometricGate.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";

const itemA = { key: "desk-1:a1", desktopId: "desk-1", id: "a1" };
const itemB = { key: "desk-1:a2", desktopId: "desk-1", id: "a2" };

function listTsFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    const stat = statSync(full);
    if (stat.isDirectory()) out.push(...listTsFiles(full));
    else if (/\.(ts|tsx)$/.test(name)) out.push(full);
  }
  return out;
}

test("only allow and allowSession require biometric verification; deny never prompts", async () => {
  assert.equal(needsBiometricCheck("allow"), true);
  assert.equal(needsBiometricCheck("allowSession"), true);
  assert.equal(needsBiometricCheck("deny"), false);

  let authCalls = 0;
  const decided = [];
  const grace = createBiometricGrace(BIOMETRIC_GRACE_MS, () => 1000);
  const decide = wrapDecideWithBiometric({
    decide: async (item, decision) => {
      decided.push([item.key, decision]);
    },
    isEnabled: () => true,
    isDemo: () => false,
    isGraceValid: () => grace.isValid(),
    markVerified: () => grace.markVerified(),
    authenticate: async () => {
      authCalls += 1;
      return true;
    },
    isStillCurrent: () => true,
  });

  await decide(itemA, "deny");
  assert.equal(authCalls, 0);
  assert.deepEqual(decided, [["desk-1:a1", "deny"]]);
});

test("grace window skips re-prompting for 60 seconds and clears immediately on background", async () => {
  let now = 10_000;
  let authCalls = 0;
  const decided = [];
  const grace = createBiometricGrace(BIOMETRIC_GRACE_MS, () => now);
  const decide = wrapDecideWithBiometric({
    decide: async (item, decision) => {
      decided.push([item.key, decision]);
    },
    isEnabled: () => true,
    isDemo: () => false,
    isGraceValid: () => grace.isValid(),
    markVerified: () => grace.markVerified(),
    authenticate: async () => {
      authCalls += 1;
      return true;
    },
    isStillCurrent: () => true,
  });

  await decide(itemA, "allow");
  assert.equal(authCalls, 1);

  now += BIOMETRIC_GRACE_MS - 1;
  await decide(itemB, "allowSession");
  assert.equal(authCalls, 1);

  now += 1;
  await decide(itemA, "allow");
  assert.equal(authCalls, 2);

  now += 100;
  grace.invalidate();
  await decide(itemB, "allow");
  assert.equal(authCalls, 3);
  assert.equal(decided.length, 4);
});

test("cancelled or failed biometric prompt leaves the approval pending without calling decide", async () => {
  const decided = [];
  const grace = createBiometricGrace(BIOMETRIC_GRACE_MS, () => 1000);
  const decide = wrapDecideWithBiometric({
    decide: async (item, decision) => {
      decided.push([item.key, decision]);
    },
    isEnabled: () => true,
    isDemo: () => false,
    isGraceValid: () => grace.isValid(),
    markVerified: () => grace.markVerified(),
    authenticate: async () => false,
    isStillCurrent: () => true,
  });

  await decide(itemA, "allow");
  await decide(itemA, "allowSession");
  assert.deepEqual(decided, []);
  assert.equal(grace.isValid(), false);
});

test("if the approval changes while biometric verification is pending, never approve the new item", async () => {
  let current = [itemA];
  let resolveAuth;
  const decided = [];
  const grace = createBiometricGrace(BIOMETRIC_GRACE_MS, () => 5000);
  const decide = wrapDecideWithBiometric({
    decide: async (item, decision) => {
      decided.push([item.key, decision]);
    },
    isEnabled: () => true,
    isDemo: () => false,
    isGraceValid: () => grace.isValid(),
    markVerified: () => grace.markVerified(),
    authenticate: () => new Promise((resolve) => { resolveAuth = resolve; }),
    isStillCurrent: (target) => current.some((entry) => entry.key === target.key && entry.id === target.id && entry.desktopId === target.desktopId),
  });

  const pending = decide(itemA, "allow");
  current = [itemB];
  resolveAuth(true);
  await pending;

  assert.deepEqual(decided, []);
});

test("demo mode and disabled setting bypass biometric prompts", async () => {
  let authCalls = 0;
  let enabled = false;
  let demo = false;
  const decided = [];
  const decide = wrapDecideWithBiometric({
    decide: async (item, decision) => {
      decided.push([item.key, decision]);
    },
    isEnabled: () => enabled,
    isDemo: () => demo,
    isGraceValid: () => false,
    markVerified: () => undefined,
    authenticate: async () => {
      authCalls += 1;
      return true;
    },
    isStillCurrent: () => true,
  });

  await decide(itemA, "allow");
  enabled = true;
  demo = true;
  await decide(itemB, "allowSession");

  assert.equal(authCalls, 0);
  assert.deepEqual(decided, [
    ["desk-1:a1", "allow"],
    ["desk-1:a2", "allowSession"],
  ]);
});

test("toggling biometric setting verifies on both enable and disable and blocks when unavailable", async () => {
  const intents = [];
  let stored = false;
  let verified = 0;
  let invalidated = 0;

  const unavailable = await toggleBiometricSetting({
    current: false,
    next: true,
    demo: false,
    availability: "not-enrolled",
    authenticate: async (intent) => {
      intents.push(intent);
      return true;
    },
    save: async (next) => { stored = next; },
    markVerified: () => { verified += 1; },
    invalidate: () => { invalidated += 1; },
  });
  assert.deepEqual(unavailable, { changed: false, reason: "unavailable" });
  assert.equal(stored, false);
  assert.deepEqual(intents, []);

  const cancelled = await toggleBiometricSetting({
    current: false,
    next: true,
    demo: false,
    availability: "ready",
    authenticate: async (intent) => {
      intents.push(intent);
      return false;
    },
    save: async (next) => { stored = next; },
    markVerified: () => { verified += 1; },
    invalidate: () => { invalidated += 1; },
  });
  assert.deepEqual(cancelled, { changed: false, reason: "cancelled" });
  assert.equal(stored, false);

  const enabled = await toggleBiometricSetting({
    current: false,
    next: true,
    demo: false,
    availability: "ready",
    authenticate: async (intent) => {
      intents.push(intent);
      return true;
    },
    save: async (next) => { stored = next; },
    markVerified: () => { verified += 1; },
    invalidate: () => { invalidated += 1; },
  });
  assert.deepEqual(enabled, { changed: true, value: true });
  assert.equal(stored, true);
  assert.equal(verified, 1);

  const disabledCancelled = await toggleBiometricSetting({
    current: true,
    next: false,
    demo: false,
    availability: "ready",
    authenticate: async (intent) => {
      intents.push(intent);
      return false;
    },
    save: async (next) => { stored = next; },
    markVerified: () => { verified += 1; },
    invalidate: () => { invalidated += 1; },
  });
  assert.deepEqual(disabledCancelled, { changed: false, reason: "cancelled" });
  assert.equal(stored, true);

  const disabled = await toggleBiometricSetting({
    current: true,
    next: false,
    demo: false,
    availability: "ready",
    authenticate: async (intent) => {
      intents.push(intent);
      return true;
    },
    save: async (next) => { stored = next; },
    markVerified: () => { verified += 1; },
    invalidate: () => { invalidated += 1; },
  });
  assert.deepEqual(disabled, { changed: true, value: false });
  assert.equal(stored, false);
  assert.equal(invalidated, 1);
  assert.deepEqual(intents, ["enable", "enable", "disable", "disable"]);
});

test("demo mode biometric toggle never writes real storage or alters real grace", async () => {
  let keychain = "on";
  let authCalls = 0;
  let saveCalls = 0;
  let verifiedCalls = 0;
  let invalidatedCalls = 0;

  const outcome = await toggleBiometricSetting({
    current: true,
    next: false,
    demo: true,
    availability: "ready",
    authenticate: async () => {
      authCalls += 1;
      return false;
    },
    save: async (value) => {
      saveCalls += 1;
      keychain = value ? "on" : "off";
    },
    markVerified: () => {
      verifiedCalls += 1;
    },
    invalidate: () => {
      invalidatedCalls += 1;
    },
  });

  assert.deepEqual(outcome, { changed: true, value: false });
  assert.equal(authCalls, 0);
  assert.equal(saveCalls, 0);
  assert.equal(verifiedCalls, 0);
  assert.equal(invalidatedCalls, 0);
  assert.equal(keychain, "on");
});

test("every mobile approval entry point routes through useApprovals and wrapDecideWithBiometric", () => {
  const root = path.resolve("src/mobile");
  const files = [...listTsFiles(path.join(root, "app")), ...listTsFiles(path.join(root, "src"))];
  const callers = [];
  for (const file of files) {
    const rel = path.relative(root, file).replace(/\\/g, "/");
    const source = readFileSync(file, "utf8");
    if (source.includes('"approvals.decide"') || source.includes("'approvals.decide'")) {
      callers.push(rel);
    }
  }
  assert.deepEqual(
    callers.sort(),
    ["src/core/demo/demoClient.ts", "src/ui/approvals/useApprovals.ts"],
  );

  const useApprovalsSource = readFileSync(path.join(root, "src/ui/approvals/useApprovals.ts"), "utf8");
  assert.ok(useApprovalsSource.includes("wrapDecideWithBiometric"));

  for (const entry of ["app/(tabs)/approvals.tsx", "app/session.tsx", "src/ui/home/SessionList.tsx"]) {
    const src = readFileSync(path.join(root, entry), "utf8");
    assert.ok(src.includes("useApprovals"), `${entry} must use useApprovals`);
  }

  for (const key of [
    "biometricSection",
    "biometricTitle",
    "biometricHint",
    "biometricDemoHint",
    "biometricReadError",
    "biometricSaveFailed",
    "biometricNoHardware",
    "biometricNotEnrolled",
    "biometricPromptApprove",
    "biometricPromptEnable",
    "biometricPromptDisable",
  ]) {
    assert.ok(zh[key], `zh missing ${key}`);
    assert.ok(en[key], `en missing ${key}`);
  }
});
