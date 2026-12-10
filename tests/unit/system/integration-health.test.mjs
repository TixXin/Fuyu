import assert from "node:assert/strict";
import test from "node:test";
import {
  evaluateIntegrationNotices,
  exceedsFailureThreshold,
  FAILURE_COUNT_THRESHOLD,
  FAILURE_DURATION_MS,
  failureNoticeSignature,
  healthTone,
  isFailureHealth,
} from "../../../src/desktop/ui/lib/integration-health/health.ts";
import {
  INTEGRATION_HEALTH_DISMISSED_KEY,
  loadDismissedIntegrationNotices,
  saveDismissedIntegrationNotices,
} from "../../../src/desktop/ui/lib/integration-health/storage.ts";

function memoryStorage() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    removeItem: (key) => map.delete(key),
  };
}

test("exceedsFailureThreshold triggers on consecutive count or 30-minute duration", () => {
  const base = 1_000_000;
  assert.equal(exceedsFailureThreshold({ status: "ok", consecutiveFailures: 0 }, base), false);
  assert.equal(
    exceedsFailureThreshold(
      { status: "networkFailed", consecutiveFailures: FAILURE_COUNT_THRESHOLD - 1, firstFailureAt: base - 10_000 },
      base,
    ),
    false,
  );
  assert.equal(
    exceedsFailureThreshold(
      { status: "networkFailed", consecutiveFailures: FAILURE_COUNT_THRESHOLD, firstFailureAt: base - 10_000 },
      base,
    ),
    true,
  );
  assert.equal(
    exceedsFailureThreshold(
      { status: "authFailed", consecutiveFailures: 1, firstFailureAt: base - FAILURE_DURATION_MS },
      base,
    ),
    true,
  );
});

test("evaluateIntegrationNotices emits once per failure episode and resets on recovery", () => {
  const now = 5_000_000;
  const failing = {
    sourceKey: "calendar:work",
    label: "Work",
    health: {
      status: "authFailed",
      consecutiveFailures: 3,
      firstFailureAt: now - 60_000,
      errorCode: "calendar.login",
    },
  };

  const first = evaluateIntegrationNotices([failing], now, {});
  assert.equal(first.toNotify.length, 1);
  assert.equal(first.toNotify[0].signature, failureNoticeSignature("calendar:work", failing.health));
  assert.equal(first.changed, true);

  const repeat = evaluateIntegrationNotices([failing], now + 60_000, first.nextDismissed);
  assert.equal(repeat.toNotify.length, 0);
  assert.equal(repeat.changed, false);

  const recovered = evaluateIntegrationNotices(
    [{ sourceKey: "calendar:work", label: "Work", health: { status: "ok", consecutiveFailures: 0, lastSuccessAt: now + 120_000 } }],
    now + 120_000,
    repeat.nextDismissed,
  );
  assert.equal(recovered.toNotify.length, 0);
  assert.equal(recovered.changed, true);
  assert.deepEqual(recovered.nextDismissed, {});

  const secondEpisode = evaluateIntegrationNotices(
    [{
      sourceKey: "calendar:work",
      label: "Work",
      health: {
        status: "authFailed",
        consecutiveFailures: 3,
        firstFailureAt: now + 180_000,
        errorCode: "calendar.login",
      },
    }],
    now + 200_000,
    recovered.nextDismissed,
  );
  assert.equal(secondEpisode.toNotify.length, 1);
});

test("storage round-trips dismissed signatures and clears empty state", () => {
  const storage = memoryStorage();
  saveDismissedIntegrationNotices({ "mail:a@example.com": "sig-1" }, storage);
  assert.equal(storage.getItem(INTEGRATION_HEALTH_DISMISSED_KEY), '{"mail:a@example.com":"sig-1"}');
  assert.deepEqual(loadDismissedIntegrationNotices(storage), { "mail:a@example.com": "sig-1" });

  saveDismissedIntegrationNotices({}, storage);
  assert.equal(storage.getItem(INTEGRATION_HEALTH_DISMISSED_KEY), null);
  assert.deepEqual(loadDismissedIntegrationNotices(storage), {});
});

test("healthTone and isFailureHealth map all statuses", () => {
  assert.equal(healthTone("ok"), "ok");
  assert.equal(healthTone("rateLimited"), "warn");
  assert.equal(healthTone("authFailed"), "error");
  assert.equal(healthTone("networkFailed"), "error");
  assert.equal(healthTone("configError"), "error");
  assert.equal(isFailureHealth({ status: "ok", consecutiveFailures: 0 }), false);
  assert.equal(isFailureHealth({ status: "configError", consecutiveFailures: 1 }), true);
});
