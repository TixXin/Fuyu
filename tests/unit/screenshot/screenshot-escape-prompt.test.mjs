import assert from "node:assert/strict";
import test from "node:test";
import { ESCAPE_PROMPT_MS, escapeStep } from "../../../src/desktop/ui/windows/screenshot/escapePrompt.ts";

test("the press that raised the prompt from the native side does not also confirm it", () => {
  assert.equal(escapeStep(true, false, 1_000, 995), "ignore");
  assert.equal(escapeStep(true, false, 1_000, 1_020), "ignore");
  assert.equal(escapeStep(true, false, 1_000, 1_150), "quit");
});

test("a press after the prompt expired asks again even if its timer has not run yet", () => {
  assert.equal(escapeStep(true, false, 1_000, 1_000 + ESCAPE_PROMPT_MS), "quit");
  assert.equal(escapeStep(true, false, 1_000, 1_001 + ESCAPE_PROMPT_MS), "ask");
});
