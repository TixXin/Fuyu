import assert from "node:assert/strict";
import { test } from "node:test";
import { aggregateContributions } from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  EMPTY_HELD_PREVIEW_STATE,
  heldOnHover,
  hoverHeldPreviewState,
  remainingAtHover,
  syncHeldPreviewState,
  touchHeldPreviewState,
} from "../../../src/desktop/ui/features/messages/island/heldPreview.ts";
import { BAR_HEIGHT, FIT_ROUNDS, fitGrow, INITIAL_FIT, MAX_GROWN_HEIGHT, stepFit, WRAP_ROUNDS } from "../../../src/desktop/ui/features/messages/island/summaryFit.ts";

const fits = { deficit: 0, available: 300, chrome: 0, content: 0 };

test("a message that fits on one line leaves the bar alone", () => {
  assert.equal(stepFit(INITIAL_FIT, fits), INITIAL_FIT);
  assert.equal(fitGrow(INITIAL_FIT), null);
});

test("a cut-off message widens the bar by what was cut, then stops once it fits", () => {
  const wider = stepFit(INITIAL_FIT, { ...fits, deficit: 57.4 });
  assert.equal(wider.wrap, false);
  assert.ok(wider.extra >= 58);
  assert.deepEqual(fitGrow(wider), { width: wider.extra, height: BAR_HEIGHT });
  assert.equal(stepFit(wider, { ...fits, available: 358 }), wider);
});

test("when the bar stops getting wider the message wraps instead", () => {
  const asked = stepFit(INITIAL_FIT, { ...fits, deficit: 400 });
  const capped = stepFit(asked, { ...fits, deficit: 220, available: 300 });
  assert.equal(capped.wrap, true);
  assert.equal(capped.extra, asked.extra);
});

test("a bar that keeps widening a little still wraps after a few rounds", () => {
  let state = INITIAL_FIT;
  for (let round = 0; round < FIT_ROUNDS; round++) state = stepFit(state, { ...fits, deficit: 40, available: 300 + round * 50 });
  assert.equal(state.wrap, false);
  assert.equal(stepFit(state, { ...fits, deficit: 40, available: 600 }).wrap, true);
});

test("a wrapped message grows the bar to its text and scrolls past the ceiling", () => {
  const wrapped = { ...INITIAL_FIT, extra: 180, wrap: true, rounds: 1 };
  const twoLines = stepFit(wrapped, { ...fits, chrome: 18, content: 36.4 });
  assert.equal(twoLines.height, 55);
  assert.equal(twoLines.scroll, false);
  assert.equal(stepFit(twoLines, { ...fits, chrome: 18, content: 36.4 }), twoLines);
  const exactCeiling = stepFit(wrapped, { ...fits, chrome: 18, content: MAX_GROWN_HEIGHT - 18 });
  assert.equal(exactCeiling.height, MAX_GROWN_HEIGHT);
  assert.equal(exactCeiling.scroll, false);
  const overflow = stepFit(wrapped, { ...fits, chrome: 18, content: 400 });
  assert.equal(overflow.height, MAX_GROWN_HEIGHT);
  assert.equal(overflow.scroll, true);
  assert.equal(stepFit(overflow, { ...fits, chrome: 18, content: 36.4 }).scroll, false);
  assert.equal(stepFit(wrapped, { ...fits, chrome: 18, content: 10 }), wrapped);
});

test("wrapped height adjustments stop after the round cap so jitter cannot oscillate forever", () => {
  let state = { ...INITIAL_FIT, extra: 180, wrap: true, rounds: 1 };
  for (let round = 0; round < WRAP_ROUNDS; round++) {
    const next = stepFit(state, { ...fits, chrome: 18, content: round % 2 === 0 ? 36 : 56 });
    assert.notEqual(next, state);
    state = next;
  }
  assert.equal(stepFit(state, { ...fits, chrome: 18, content: 72 }), state);
});

test("the summary's grown size reaches the shell and an equal one keeps the same object", () => {
  const grow = { width: 120, height: 74 };
  const first = aggregateContributions([[{ kind: "summary", item: "messages.summary", grow }]], true);
  assert.deepEqual(first.summaryGrow, grow);
  const again = aggregateContributions([[{ kind: "summary", item: "messages.summary", grow: { ...grow } }]], true, first);
  assert.equal(again, first);
  assert.equal(aggregateContributions([[{ kind: "summary", item: "messages.summary" }]], true, first).summaryGrow, null);
});

test("a preview dropped while hovered keeps the time it had left when the hover began", () => {
  assert.equal(remainingAtHover(9_000, 6_000, 5_000), 3_000);
  assert.equal(remainingAtHover(9_000, 6_000, 7_500), 1_500);
  assert.equal(remainingAtHover(5_000, 6_000, 1_000), 0);
});

test("leaving starts the countdown and coming back pauses it with what is left", () => {
  const held = { preview: { source: "qq", title: "A", body: "B", receivedAt: 1 }, key: "k", remaining: 3_000, deadline: null };
  const left = heldOnHover(held, false, 10_000);
  assert.equal(left.deadline, 13_000);
  const back = heldOnHover(left, true, 11_200);
  assert.deepEqual([back.remaining, back.deadline], [1_800, null]);
  assert.equal(heldOnHover(back, true, 12_000), back);
  assert.equal(heldOnHover(null, false, 1), null);
});

test("syncHeldPreviewState keeps the preview continuously without a null frame when expiring during hover", () => {
  const msg = { source: "wechat", title: "群聊", body: "超长消息内容", receivedAt: 1000 };
  const shown = syncHeldPreviewState(EMPTY_HELD_PREVIEW_STATE, msg, true, 1_000);
  assert.equal(shown.seen?.preview, msg);
  assert.equal(shown.held, null);
  assert.equal(syncHeldPreviewState(shown, { ...msg }, true, 1_500), shown);

  const hovered = hoverHeldPreviewState(shown, true, 2_500);
  const expired = syncHeldPreviewState(hovered, null, true, 6_000);
  assert.equal(expired.held?.preview, msg);
  assert.equal(expired.held?.remaining, 3_500);
  assert.equal(expired.held?.deadline, null);
  assert.equal(syncHeldPreviewState(expired, null, true, 6_100), expired);

  const left = hoverHeldPreviewState(expired, false, 8_000);
  assert.equal(left.held?.deadline, 11_500);
  const reentered = hoverHeldPreviewState(left, true, 9_000);
  assert.equal(reentered.held?.remaining, 2_500);
  assert.equal(reentered.held?.deadline, null);

  const cleared = syncHeldPreviewState(reentered, null, false, 9_500);
  assert.equal(cleared.held, null);
  assert.equal(cleared.seen, null);
  assert.equal(cleared.hoverSince, null);
});

test("syncHeldPreviewState does not hold a preview the user already clicked to dismiss", () => {
  const msg = { source: "qq", title: "小林", body: "你好", receivedAt: 2000 };
  const shown = syncHeldPreviewState(EMPTY_HELD_PREVIEW_STATE, msg, true, 2_000);
  const hovered = hoverHeldPreviewState(shown, true, 2_200);
  const touched = touchHeldPreviewState(hovered);
  const dismissed = syncHeldPreviewState(touched, null, true, 2_400);
  assert.equal(dismissed.held, null);
  assert.equal(dismissed.seen, null);
});
