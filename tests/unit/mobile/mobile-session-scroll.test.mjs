import assert from "node:assert/strict";
import test from "node:test";
import { fetchEarlier, mergeMessages } from "../../../src/mobile/src/core/transcriptSync.ts";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";
import { hasFreshTailMessage, latestMessageSeq } from "../../../src/mobile/src/ui/session/sessionControl.ts";
import {
  filterMessagesForViewport,
  hasNewKey,
  INITIAL_SCROLL_STATE,
  isPinnedToBottom,
  JUMP_SHOW_THRESHOLD,
  markFreshContent,
  nextFrozenViewport,
  keepReadingPosition,
  onJumpTimeout,
  onJumpToLatest,
  onScrollPosition,
  onScrollSettled,
  onUserDragBegin,
  onUserDragEnd,
  PINNED_THRESHOLD,
  selectStreamDraftForViewport,
  selectWorkingForViewport,
  shouldAutoFollow,
  shouldFreezeViewport,
  shouldShowJumpButton,
} from "../../../src/mobile/src/ui/session/sessionScroll.ts";
import { applyStreamEvent, reconcileStreamDraft } from "../../../src/mobile/src/ui/session/transcriptStream.ts";
import { buildTurns } from "../../../src/mobile/src/ui/session/turns.ts";

const user = (id, seq, text, timestamp) => ({ id, seq, role: "user", blocks: [{ kind: "text", text }], ...(timestamp ? { timestamp } : {}) });
const said = (id, seq, blocks, timestamp) => ({ id, seq, role: "assistant", blocks, ...(timestamp ? { timestamp } : {}) });
const results = (id, seq, blocks) => ({ id, seq, role: "user", blocks });

test("L-42: pinned at bottom follows new messages, stream growth, header resize, and keyboard/composer resize without locking MVCP", () => {
  assert.equal(isPinnedToBottom(0), true);
  assert.equal(isPinnedToBottom(PINNED_THRESHOLD), true);
  assert.equal(isPinnedToBottom(PINNED_THRESHOLD + 1), false);
  assert.equal(isPinnedToBottom(-12), true);

  const pinned = INITIAL_SCROLL_STATE;
  assert.equal(shouldFreezeViewport(pinned), false);
  assert.equal(shouldShowJumpButton(pinned), false);
  assert.equal(shouldAutoFollow(pinned, "tail-message"), true);
  assert.equal(shouldAutoFollow(pinned, "stream-update"), true);
  assert.equal(shouldAutoFollow(pinned, "header-resize"), true);
  assert.equal(shouldAutoFollow(pinned, "viewport-resize"), true);
  assert.equal(shouldAutoFollow(pinned, "content-resize"), true);
  assert.equal(shouldAutoFollow(pinned, "load-earlier"), false);
});

test("L-42: scrolling up locks visible content position, never drags user back, and shows jump button with unread indicator", () => {
  let state = INITIAL_SCROLL_STATE;
  state = onUserDragBegin(state, 0);
  assert.equal(shouldAutoFollow(state, "stream-update"), false);
  assert.equal(shouldAutoFollow(state, "header-resize"), false);
  assert.equal(shouldFreezeViewport(state), true);

  state = onScrollPosition(state, 96);
  state = onUserDragEnd(state, 96);
  assert.equal(state.pinned, false);
  assert.equal(shouldFreezeViewport(state), true);
  assert.equal(shouldAutoFollow(state, "tail-message"), false);
  assert.equal(shouldAutoFollow(state, "stream-update"), false);
  assert.equal(shouldAutoFollow(state, "viewport-resize"), false);
  assert.equal(shouldShowJumpButton(state), false);

  state = markFreshContent(state);
  assert.equal(state.fresh, true);
  assert.equal(shouldShowJumpButton(state), true);

  let scrolledFar = onScrollPosition(INITIAL_SCROLL_STATE, JUMP_SHOW_THRESHOLD + 20);
  assert.equal(scrolledFar.pinned, false);
  assert.equal(scrolledFar.fresh, false);
  assert.equal(shouldShowJumpButton(scrolledFar), true);
  assert.equal(shouldFreezeViewport(scrolledFar), true);
});

test("L-42: flicking up from near bottom immediately unpins using targetContentOffset", () => {
  let state = onUserDragBegin(INITIAL_SCROLL_STATE, 0);
  state = onScrollPosition(state, 24);
  state = onUserDragEnd(state, 24, 320);
  assert.equal(state.pinned, false);
  assert.equal(shouldAutoFollow(state, "stream-update"), false);
  assert.equal(shouldFreezeViewport(state), true);
});

test("L-42: tapping jump-to-latest stays pinned during scroll animation, cancels if user grabs mid-flight, and handles timeout", () => {
  let away = markFreshContent(onScrollPosition(INITIAL_SCROLL_STATE, 480));
  assert.equal(shouldShowJumpButton(away), true);

  let jumping = onJumpToLatest(away, true);
  assert.equal(jumping.pinned, true);
  assert.equal(jumping.jumping, true);
  assert.equal(jumping.fresh, false);
  assert.equal(shouldShowJumpButton(jumping), false);
  assert.equal(shouldFreezeViewport(jumping), false);

  jumping = onScrollPosition(jumping, 260);
  assert.equal(jumping.pinned, true);
  assert.equal(jumping.jumping, true);

  const arrived = onScrollPosition(jumping, 8);
  assert.equal(arrived.pinned, true);
  assert.equal(arrived.jumping, false);
  assert.equal(shouldAutoFollow(arrived, "stream-update"), true);

  const grabbed = onUserDragBegin(jumping, 240);
  assert.equal(grabbed.jumping, false);
  assert.equal(grabbed.dragging, true);
  assert.equal(shouldAutoFollow(grabbed, "stream-update"), false);

  const timedOut = onJumpTimeout(jumping);
  assert.equal(timedOut.jumping, false);

  const reduced = onJumpToLatest(away, false);
  assert.equal(reduced.pinned, true);
  assert.equal(reduced.jumping, false);

  const settledBack = onScrollSettled(away, 0);
  assert.equal(settledBack.pinned, true);
  assert.equal(settledBack.fresh, false);
});

test("L-42: new approval keys trigger follow when pinned and unread dot when scrolled up", () => {
  const prev = new Set(["d1:a1"]);
  assert.equal(hasNewKey(prev, ["d1:a1"]), false);
  assert.equal(hasNewKey(prev, ["d1:a1", "d1:a2"]), true);
  assert.equal(hasNewKey(prev, []), false);

  const pinnedMarked = markFreshContent(INITIAL_SCROLL_STATE);
  assert.equal(pinnedMarked.fresh, false);

  const away = onScrollPosition(INITIAL_SCROLL_STATE, 300);
  const awayMarked = markFreshContent(away);
  assert.equal(awayMarked.fresh, true);
});

test("L-42 + L-21: continuous load-earlier paging never jumps scroll position or triggers unread dot", async () => {
  const total = 520;
  const all = Array.from({ length: total }, (_, index) => ({
    id: `m-${index + 1}`,
    seq: index + 1,
    role: index % 2 === 0 ? "user" : "assistant",
    blocks: [{ kind: "text", text: `msg ${index + 1}` }],
  }));
  const request = async ({ limit, before }) => {
    const end = before ? Number(before) - 1 : all.length;
    const start = Math.max(0, end - limit);
    return { messages: all.slice(start, end), nextCursor: String(end), hasMore: start > 0 };
  };

  let messages = all.slice(total - 80);
  let seenLatest = latestMessageSeq(messages);
  let scrollState = onScrollPosition(INITIAL_SCROLL_STATE, 1800);
  assert.equal(shouldFreezeViewport(scrollState), true);

  for (let pageIndex = 0; pageIndex < 3; pageIndex += 1) {
    const page = await fetchEarlier(request, { provider: "claudeCode", sessionId: "s-long" }, messages, 150);
    assert.ok(page.messages.length > 0);
    messages = mergeMessages(messages, page.messages);
    const nextLatest = latestMessageSeq(messages);
    assert.equal(nextLatest, seenLatest);
    assert.equal(hasFreshTailMessage(seenLatest, nextLatest, !scrollState.pinned), false);
    assert.equal(shouldAutoFollow(scrollState, "load-earlier"), false);
    assert.equal(shouldFreezeViewport(scrollState), true);
    assert.equal(scrollState.fresh, false);
  }
  assert.equal(messages[0].seq, 1);
});

test("L-43: streaming draft sits before the changes card in the exact slot and id that the formal message takes over", () => {
  const baseMessages = [
    user("m1", 1, "fix resize", 1000),
    said("m2", 2, [{ kind: "toolUse", callId: "c1", name: "Edit", input: JSON.stringify({ file_path: "src/a.ts", old_string: "a", new_string: "b" }) }], 2000),
    results("m3", 3, [{ kind: "toolResult", callId: "c1", output: "ok", isError: false, truncated: false, added: 1, removed: 1 }]),
    said("m4", 4, [{ kind: "text", text: "Initial reply." }], 3000),
  ];

  const draft = applyStreamEvent(
    null,
    {
      provider: "claudeCode",
      sessionId: "s-need",
      streamId: "st-1",
      messageId: "m5",
      phase: "delta",
      seq: 1,
      baseSeq: 4,
      text: "Follow-up explanation",
    },
    4,
    4000,
  );

  const duringStream = buildTurns(pairTools(baseMessages), false, draft);
  assert.deepEqual(
    duringStream.map((row) => `${row.kind}:${row.id}`),
    ["message:m1", "work:work:m1", "message:m4:answer", "stream:m5:answer", "changes:changes:work:m1"],
  );

  const withFormal = [...baseMessages, said("m5", 5, [{ kind: "text", text: "Follow-up explanation done." }], 5000)];
  const reconciled = reconcileStreamDraft(draft, withFormal);
  assert.equal(reconciled.draft, null);
  assert.deepEqual(reconciled.replacedIds, ["m5"]);

  const afterFormal = buildTurns(pairTools(withFormal), false, reconciled.draft);
  assert.deepEqual(
    afterFormal.map((row) => `${row.kind}:${row.id}`),
    ["message:m1", "work:work:m1", "message:m4:answer", "message:m5:answer", "changes:changes:work:m1"],
  );

  const invertedDuring = [...duringStream].reverse();
  const invertedAfter = [...afterFormal].reverse();
  assert.deepEqual(
    invertedDuring.map((row) => row.id),
    invertedAfter.map((row) => row.id),
  );
});

test("L-43: duplicate draft whose formal message already exists does not duplicate row keys, and empty session renders draft", () => {
  const draft = applyStreamEvent(
    null,
    {
      provider: "claudeCode",
      sessionId: "s1",
      streamId: "st-2",
      messageId: "m10",
      phase: "done",
      seq: 2,
      text: "Hello",
    },
    9,
    1000,
  );

  const emptyRows = buildTurns([], true, draft);
  assert.deepEqual(
    emptyRows.map((row) => `${row.kind}:${row.id}`),
    ["stream:m10"],
  );

  const alreadyFormal = [user("m9", 9, "hi"), said("m10", 10, [{ kind: "text", text: "Hello" }])];
  const deduped = buildTurns(pairTools(alreadyFormal), false, draft);
  assert.deepEqual(
    deduped.map((row) => `${row.kind}:${row.id}`),
    ["message:m9", "message:m10"],
  );
});

test("L-59: scrolling up while streaming or near ChangesCard freezes live growth and tail arrivals while keeping load-earlier intact", () => {
  const baseMessages = [
    user("m1", 10, "fix resize", 1000),
    said("m2", 11, [{ kind: "toolUse", callId: "c1", name: "Edit", input: JSON.stringify({ file_path: "src/a.ts", old_string: "a", new_string: "b" }) }], 2000),
    results("m3", 12, [{ kind: "toolResult", callId: "c1", output: "ok", isError: false, truncated: false, added: 1, removed: 1 }]),
    said("m4", 13, [{ kind: "text", text: "Previous reply." }], 3000),
  ];

  const draftStart = applyStreamEvent(
    null,
    { provider: "claudeCode", sessionId: "s-need", streamId: "st-1", messageId: "m5", phase: "delta", seq: 1, baseSeq: 13, text: "First line" },
    13,
    4000,
  );
  const draftLonger = applyStreamEvent(
    draftStart,
    { provider: "claudeCode", sessionId: "s-need", streamId: "st-1", messageId: "m5", phase: "delta", seq: 2, text: "\nSecond\nThird\nFourth" },
    13,
    4500,
  );

  let frozen = nextFrozenViewport(null, false, { maxSeq: 13, streamDraft: draftStart, working: false });
  assert.equal(frozen, null);

  frozen = nextFrozenViewport(frozen, true, { maxSeq: 13, streamDraft: draftStart, working: false });
  assert.deepEqual(frozen, { maxSeq: 13, streamDraft: draftStart, working: false });

  frozen = nextFrozenViewport(frozen, true, { maxSeq: 14, streamDraft: draftLonger, working: true });
  assert.equal(frozen?.streamDraft?.text, "First line");
  assert.equal(frozen?.maxSeq, 13);
  assert.equal(frozen?.working, false);

  const withFormalAndEarlier = [
    user("m0", 1, "earlier history", 500),
    ...baseMessages,
    said("m5", 14, [{ kind: "text", text: "First line\nSecond\nThird\nFourth\nDone." }], 5000),
  ];

  const shownMessages = filterMessagesForViewport(withFormalAndEarlier, frozen);
  assert.deepEqual(
    shownMessages.map((m) => m.id),
    ["m0", "m1", "m2", "m3", "m4"],
  );
  assert.equal(selectStreamDraftForViewport(null, frozen)?.text, "First line");
  assert.equal(selectWorkingForViewport(true, frozen), false);

  const rowsWhileScrolledUp = buildTurns(
    pairTools(shownMessages),
    selectWorkingForViewport(true, frozen),
    selectStreamDraftForViewport(null, frozen),
  );
  const streamRow = rowsWhileScrolledUp.find((row) => row.kind === "stream");
  assert.equal(streamRow?.draft.text, "First line");
  assert.equal(rowsWhileScrolledUp.some((row) => row.kind === "message" && row.message.id === "m5"), false);

  const unfrozen = nextFrozenViewport(frozen, false, { maxSeq: 14, streamDraft: null, working: false });
  assert.equal(unfrozen, null);
  const rowsBackAtBottom = buildTurns(
    pairTools(filterMessagesForViewport(withFormalAndEarlier, unfrozen)),
    selectWorkingForViewport(false, unfrozen),
    selectStreamDraftForViewport(null, unfrozen),
  );
  assert.equal(rowsBackAtBottom.some((row) => row.kind === "message" && row.message.id === "m5"), true);
  assert.equal(rowsBackAtBottom.some((row) => row.kind === "stream"), false);
});

test("L-75: growth below the reading point moves the offset by the same amount, also when it arrives in two layouts", () => {
  const reading = onUserDragEnd(onScrollPosition(onUserDragBegin(INITIAL_SCROLL_STATE, 0), 300), 300);
  const first = keepReadingPosition(reading, 311);
  assert.equal(first.offsetY, 611);
  assert.equal(keepReadingPosition(first, 11).offsetY, 622);
  assert.equal(keepReadingPosition(reading, -120).offsetY, 180);
  assert.equal(keepReadingPosition(reading, -900).offsetY, 0);
  assert.equal(keepReadingPosition(reading, 0), null);
  assert.equal(keepReadingPosition(reading, Number.NaN), null);
  assert.equal(keepReadingPosition(INITIAL_SCROLL_STATE, 243), null);
});
