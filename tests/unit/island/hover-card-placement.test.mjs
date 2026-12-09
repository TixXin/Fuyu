import assert from "node:assert/strict";
import test from "node:test";
import { CARD_OFFSET, cardLeft, cardTop } from "../../../src/components/hoverCardPlacement.ts";

const covers = (left, pointer) => left < pointer + 22 && left + 200 > pointer - 8;

test("the card stays centred when the cursor is clear of it or there is no pointer", () => {
  assert.equal(cardLeft(300, 200, 600, null), 200);
  assert.equal(cardLeft(300, 200, 600, 120), 200);
  assert.equal(cardLeft(300, 200, 600, 420), 200);
});

test("a card the cursor would cover moves to the left of the pointer", () => {
  const left = cardLeft(300, 200, 600, 330);
  assert.equal(left, 122);
  assert.equal(covers(left, 330), false);
});

test("without room on the left it goes to the right of the pointer, inside the window", () => {
  const left = cardLeft(150, 200, 600, 100);
  assert.equal(left, 122);
  assert.equal(covers(left, 100), false);
  assert.equal(cardLeft(150, 200, 230, 100), 22);
});

test("cardTop places card below when space permits and flips above near bottom limit", () => {
  assert.equal(cardTop(40, 62, 70, 240), 62 + CARD_OFFSET);
  assert.equal(cardTop(200, 222, 70, 240), 200 - CARD_OFFSET - 70);
  assert.equal(cardTop(30, 52, 70, 80), 52 + CARD_OFFSET);
});
