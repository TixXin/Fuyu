import assert from "node:assert/strict";
import test from "node:test";
import { outboxProblemKey, stopFailureKey } from "../../../src/mobile/src/ui/session/failureText.ts";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";

const raw = /ADAPTER|TOO_LARGE|REJECTED|_ERROR|[A-Z]{4,}_[A-Z]/;

test("an unknown or machine code in the outbox falls back to plain text, never the raw code", () => {
  for (const problemCode of ["ADAPTER_ERROR", "ADAPTER_REJECTED", "EFFORT_SWITCH_FAILED", "SOMETHING_NEW", undefined]) {
    const key = outboxProblemKey({ problemCode, attachments: [] });
    assert.equal(key, "outboxErrGeneric", String(problemCode));
  }
});

test("a too large message names the size problem, with or without an attachment", () => {
  assert.equal(outboxProblemKey({ problemCode: "TOO_LARGE", attachments: [] }), "outboxErrTooLarge");
  assert.equal(outboxProblemKey({ problemCode: "TOO_LARGE" }), "outboxErrTooLarge");
  assert.equal(outboxProblemKey({ problemCode: "TOO_LARGE", attachments: [{ name: "a.bin" }] }, "lan"), "outboxErrTooLarge");
  assert.equal(outboxProblemKey({ problemCode: "TOO_LARGE", attachments: [{ name: "a.bin" }] }, "relay"), "attachOutboxTooLargeRelay");
});

test("pairing and connection codes thrown while sending keep their own explanation", () => {
  assert.equal(outboxProblemKey({ problemCode: "NOT_PAIRED" }), "errNOT_PAIRED");
  assert.equal(outboxProblemKey({ problemCode: "REJECTED" }), "errREJECTED");
  assert.equal(outboxProblemKey({ problemCode: "NO_LINK" }), "errNO_LINK");
});

test("a busy phone upload keeps its own wording, a busy computer keeps the pairing one", () => {
  assert.equal(outboxProblemKey({ problemCode: "BUSY", attachments: [{ name: "a" }] }), "attachErrBusy");
  assert.equal(outboxProblemKey({ problemCode: "BUSY" }), "errBUSY");
  assert.equal(outboxProblemKey({ problemCode: "TIMEOUT" }), "outboxErrGeneric");
});

test("known reply errors keep their own explanation", () => {
  assert.equal(outboxProblemKey({ problemCode: "SCREEN_LOCKED" }), "replyErrLocked");
});

test("a failed stop never shows the computer's English message", () => {
  const message = "only the phone remote, or a plugin granted computer control, may prompt or stop AI sessions";
  assert.equal(stopFailureKey({ stopped: false, message, errorCode: "ADAPTER_REJECTED" }), "composerStopFailedRetry");
  assert.equal(stopFailureKey({ stopped: false, message }), "composerStopFailedRetry");
  assert.equal(stopFailureKey({ stopped: false, errorCode: "NOT_RUNNING" }), "composerStopNotRunning");
  assert.equal(stopFailureKey({ stopped: false, errorCode: "NO_INTERRUPT_CHANNEL" }), "composerStopNoChannel");
  assert.equal(stopFailureKey({ stopped: false, errorCode: "DELIVERY_FAILED" }), "composerStopFailedRetry");
  assert.equal(stopFailureKey({ stopped: false, errorCode: "DESKTOP_CONTROL_NOT_GRANTED" }), "replyReasonControlOffBody");
  assert.equal(stopFailureKey({ stopped: false, errorCode: "SESSION_BUSY" }), "composerStopFailedRetry");
  assert.equal(stopFailureKey({ stopped: true }), null);
  assert.equal(stopFailureKey(undefined), "composerStopFailedRetry");
});

test("the new texts exist in both languages and show no codes", () => {
  for (const key of [
    "outboxErrGeneric",
    "outboxErrTooLarge",
    "attachOutboxTooLargeRelay",
    "attachPreparing",
    "attachCameraUnavailable",
    "composerStopFailedRetry",
    "composerStopNotRunning",
    "composerStopNoChannel",
  ]) {
    for (const table of [zh, en]) {
      assert.ok(table[key] && table[key].length > 5, key);
      assert.doesNotMatch(table[key], raw);
    }
  }
});
