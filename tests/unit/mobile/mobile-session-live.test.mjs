import assert from "node:assert/strict";
import { test } from "node:test";
import { buildSessionRouteParams, normalizeSessionParams } from "../../../src/mobile/src/core/routeParams.ts";
import { resolveSessionLive } from "../../../src/mobile/src/ui/session/sessionLiveState.ts";

test("offline cached session that was working before disconnect is not reported as running", () => {
  const result = resolveSessionLive({
    online: false,
    liveEntry: null,
    cachedEntry: {
      title: "Refactor parser",
      light: "working",
      cwd: "/Users/me/proj",
      remoteHost: "devbox",
      turnStartedAt: 1734200000000,
    },
    fallbackLight: "working",
  });

  assert.equal(result.working, false);
  assert.equal(result.light, null);
  assert.equal(result.turnStartedAt, undefined);
  assert.equal(result.title, "Refactor parser");
  assert.equal(result.cwd, "/Users/me/proj");
  assert.equal(result.remoteHost, "devbox");
});

test("offline non-working cached states preserve their non-running light", () => {
  const done = resolveSessionLive({
    online: false,
    liveEntry: null,
    cachedEntry: { title: "Finished", light: "done", cwd: "/repo" },
    fallbackLight: "done",
  });
  assert.equal(done.working, false);
  assert.equal(done.light, "done");

  const failed = resolveSessionLive({
    online: false,
    liveEntry: null,
    cachedEntry: null,
    fallbackLight: "failed",
  });
  assert.equal(failed.working, false);
  assert.equal(failed.light, "failed");
});

test("online working session reports running with turnStartedAt", () => {
  const live = resolveSessionLive({
    online: true,
    liveEntry: {
      title: "Running tests",
      light: "working",
      cwd: "/repo",
      remoteHost: null,
      turnStartedAt: 1734200123456,
    },
    cachedEntry: { title: "Old", light: "done", cwd: "/old" },
    fallbackLight: "done",
  });

  assert.equal(live.working, true);
  assert.equal(live.light, "working");
  assert.equal(live.turnStartedAt, 1734200123456);
  assert.equal(live.title, "Running tests");
  assert.equal(live.cwd, "/repo");
});

test("buildSessionRouteParams forwards cwd and round-trips through normalizeSessionParams", () => {
  const params = buildSessionRouteParams({
    desktopId: "desk-1",
    provider: "claudeCode",
    sessionId: "s-1",
    title: "My session",
    light: "done",
    cwd: "/Users/tixxin/Desktop/projects/Fuyu",
  });
  assert.equal(params.cwd, "/Users/tixxin/Desktop/projects/Fuyu");
  const normalized = normalizeSessionParams(params);
  assert.equal(normalized.cwd, "/Users/tixxin/Desktop/projects/Fuyu");
  assert.equal(normalized.title, "My session");

  const withoutCwd = buildSessionRouteParams({
    desktopId: "desk-1",
    provider: "claudeCode",
    sessionId: "s-2",
    cwd: null,
  });
  assert.equal("cwd" in withoutCwd, false);
});
