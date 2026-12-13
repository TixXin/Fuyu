import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { collectMobileLicenses } from "../../../scripts/mobile/gen-licenses.mjs";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import { shouldShowDesktopNotice } from "../../../src/mobile/src/ui/desktop/desktopNotice.ts";
import { GITHUB_ISSUES_URL, OFFICIAL_WEBSITE_URL, PRIVACY_POLICY_URL } from "../../../src/mobile/src/ui/settings/aboutLinks.ts";
import { MOBILE_LICENSES } from "../../../src/mobile/src/ui/settings/licenses.generated.ts";
import {
  isMissingMethod,
  isNoPermissionError,
  isOldDesktopError,
  LOAD_TIMEOUT_MS,
  readAboutMethods,
  resolveScreenState,
  SHOW_HOSTED_RELAY_OPTION,
  visibleLinkModes,
} from "../../../src/mobile/src/ui/settings/screenState.ts";
import { formatTodoDeadline } from "../../../src/mobile/src/ui/todos/todoFormat.ts";

test("resolveScreenState distinguishes all six non-ready states without guessing old desktops", () => {
  assert.equal(LOAD_TIMEOUT_MS, 8000);
  assert.equal(isOldDesktopError("UNKNOWN_METHOD"), true);
  assert.equal(isOldDesktopError("UNAVAILABLE"), true);
  assert.equal(isOldDesktopError("FAILED"), false);
  assert.equal(isNoPermissionError("NOT_GRANTED"), true);
  assert.equal(isNoPermissionError("DENIED"), true);
  assert.equal(isMissingMethod(null, "surfaces.list"), false);
  assert.equal(isMissingMethod(["desktop.about", "todos.list"], "surfaces.list"), true);
  assert.equal(isMissingMethod(["desktop.about", "surfaces.list"], "surfaces.list"), false);
  assert.deepEqual(readAboutMethods({ methods: ["a", 1, "b"] }), ["a", "b"]);
  assert.equal(readAboutMethods({}), null);

  assert.equal(resolveScreenState({ online: true, hasData: false }), "loading");
  assert.equal(resolveScreenState({ online: true, hasData: false, timedOut: true }), "error");
  assert.equal(resolveScreenState({ online: true, hasData: false, error: "FAILED" }), "error");
  assert.equal(resolveScreenState({ online: false, hasData: false }), "offline");
  assert.equal(resolveScreenState({ online: true, hasData: true, isEmpty: true }), "empty");
  assert.equal(resolveScreenState({ online: true, hasData: true, isEmpty: false }), "ready");
  assert.equal(resolveScreenState({ online: true, hasData: false, allowed: false }), "noPermission");
  assert.equal(resolveScreenState({ online: true, hasData: false, error: "NOT_GRANTED" }), "noPermission");
  assert.equal(resolveScreenState({ online: true, hasData: false, error: "UNKNOWN_METHOD" }), "oldDesktop");
  assert.equal(
    resolveScreenState({ online: true, hasData: false, requiredMethod: "surfaces.list", aboutMethods: ["desktop.about", "todos.list"] }),
    "oldDesktop",
  );
  assert.equal(
    resolveScreenState({ online: true, hasData: false, requiredMethod: "surfaces.list", aboutMethods: null }),
    "loading",
  );
});

test("hosted relay placeholder is hidden by default and controlled by its flag (L-31)", () => {
  assert.equal(SHOW_HOSTED_RELAY_OPTION, false);
  assert.deepEqual(visibleLinkModes(), ["auto", "direct", "selfHost"]);
  assert.deepEqual(visibleLinkModes(true), ["auto", "direct", "selfHost", "hosted"]);
});

test("emergency stop suppresses duplicate stop notice when TierBanner already shows stopped state (L-27)", () => {
  assert.equal(shouldShowDesktopNotice("stopped", { kind: "warn", key: "dvStoppedNotice" }), false);
  assert.equal(shouldShowDesktopNotice("stopped", { kind: "error", key: "STOPPED" }), false);
  assert.equal(shouldShowDesktopNotice("stopped", { kind: "error", key: "WINDOW_GONE" }), true);
  assert.equal(shouldShowDesktopNotice("control", { kind: "warn", key: "dvStoppedNotice" }), true);
  assert.equal(shouldShowDesktopNotice("control", null), false);
});

test("todo deadlines format by language instead of raw ISO strings (L-32)", () => {
  const zhSame = formatTodoDeadline("2026-12-15", "zh", "2026-12-13");
  assert.equal(zhSame.includes("2026-12-15"), false);
  assert.match(zhSame, /12.*15/);

  const enSame = formatTodoDeadline("2026-12-15", "en", "2026-12-13");
  assert.equal(enSame.includes("2026-12-15"), false);
  assert.match(enSame, /Dec.*15|12\/15/);

  const enNext = formatTodoDeadline("2027-01-05", "en", "2026-12-13");
  assert.match(enNext, /2027/);

  assert.equal(formatTodoDeadline("not-a-date", "zh", "2026-12-13"), "not-a-date");
});

test("about links and generated open-source licenses stay in sync with mobile dependencies (L-16)", () => {
  assert.equal(OFFICIAL_WEBSITE_URL, "https://fuyu.ing");
  assert.ok(PRIVACY_POLICY_URL.startsWith("https://fuyu.ing/"));
  assert.ok(GITHUB_ISSUES_URL.startsWith("https://github.com/TixXin/fuyu/issues"));

  const pkg = JSON.parse(readFileSync("src/mobile/package.json", "utf8"));
  const expectedNames = Object.keys(pkg.dependencies).sort((a, b) => a.localeCompare(b));
  assert.deepEqual(
    MOBILE_LICENSES.map((entry) => entry.name),
    expectedNames,
  );
  for (const entry of MOBILE_LICENSES) {
    assert.ok(entry.version.trim().length > 0, entry.name);
    assert.ok(entry.license.trim().length > 0, entry.name);
    assert.ok(entry.url.startsWith("https://"), entry.name);
  }
  const collected = collectMobileLicenses();
  assert.deepEqual(
    collected.map((entry) => entry.name),
    expectedNames,
  );
  for (const entry of collected) {
    assert.ok(entry.version.trim().length > 0, entry.name);
    assert.ok(entry.license.trim().length > 0, entry.name);
  }
});

test("user-facing settings and desktop labels avoid protocol and infrastructure jargon (L-26)", () => {
  for (const text of [zh.selfHostHelp, en.selfHostHelp]) {
    assert.equal(/mobile-relay|docker compose/i.test(text), false);
  }
  for (const text of [zh.dvTierControl, en.dvTierControl]) {
    assert.equal(/\bL2\b/i.test(text), false);
  }
});
