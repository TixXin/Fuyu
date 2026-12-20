import assert from "node:assert/strict";
import test from "node:test";
import { messageAccess } from "../../../src/mobile/src/ui/session/messageAccess.ts";

test("the bubble never hides its own text from a screen reader", () => {
  for (const mine of [true, false]) for (const screenReader of [true, false]) {
    assert.equal(messageAccess({ plain: "hello", mine, bare: false, hasMeta: false, screenReader }).bubbleFocusable, false);
  }
});

test("a screen reader user always has a copy button, including on their own messages", () => {
  assert.equal(messageAccess({ plain: "hi", mine: true, bare: false, hasMeta: false, screenReader: true }).copyButton, true);
  assert.equal(messageAccess({ plain: "hi", mine: true, bare: false, hasMeta: false, screenReader: false }).copyButton, false);
  assert.equal(messageAccess({ plain: "hi", mine: false, bare: false, hasMeta: false, screenReader: false }).copyButton, true);
});

test("nothing to copy means no copy button and no foot", () => {
  const out = messageAccess({ plain: "", mine: false, bare: true, hasMeta: false, screenReader: true });
  assert.equal(out.copyButton, false);
  assert.equal(out.foot, false);
});

test("model and time still make a foot without a copy button", () => {
  const out = messageAccess({ plain: "", mine: false, bare: false, hasMeta: true, screenReader: false });
  assert.equal(out.foot, true);
  assert.equal(out.copyButton, false);
});
