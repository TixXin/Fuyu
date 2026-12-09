import assert from "node:assert/strict";
import test from "node:test";
import { KEY_DONE, keyEvents, pressKeys } from "../../../scripts/regression/keys.mjs";

test("keys that type a character carry it, so Space and Enter activate buttons and letters reach a select", () => {
  const [spaceDown, spaceUp] = keyEvents(" ");
  assert.deepEqual(spaceDown, { type: "keyDown", modifiers: 0, key: " ", code: "Space", windowsVirtualKeyCode: 32, nativeVirtualKeyCode: 32, text: " ", unmodifiedText: " " });
  assert.equal(spaceUp.type, "keyUp");
  assert.equal(keyEvents("Enter")[0].text, "\r");
  assert.deepEqual(keyEvents("o")[0], { type: "keyDown", modifiers: 0, key: "o", code: "KeyO", windowsVirtualKeyCode: 79, nativeVirtualKeyCode: 79, text: "o", unmodifiedText: "o" });
  assert.equal(keyEvents("1")[0].code, "Digit1");
});

test("keys without a character are raw key downs, and modifiers are added up", () => {
  assert.deepEqual(keyEvents("Tab")[0], { type: "rawKeyDown", modifiers: 0, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, nativeVirtualKeyCode: 9 });
  assert.equal(keyEvents("Shift+Tab")[0].modifiers, 8);
  const [down] = keyEvents("Control+Shift+a");
  assert.equal(down.modifiers, 10);
  assert.equal(down.type, "rawKeyDown", "a shortcut does not type its letter");
  assert.throws(() => keyEvents("Hyper+Tab"), /Unknown modifier Hyper/);
  assert.throws(() => keyEvents("F13"), /Unknown key/);
});

test("pressing keys answers the page once they are sent, and answers with the error when a key is unknown", async () => {
  const sent = [];
  const send = async (method, params) => sent.push([method, params]);
  await pressKeys(send, JSON.stringify({ id: 7, keys: ["Tab", " "] }));
  assert.deepEqual(sent.slice(0, -1).map(([method, params]) => `${method}:${params.type}:${params.key}`), [
    "Input.dispatchKeyEvent:rawKeyDown:Tab",
    "Input.dispatchKeyEvent:keyUp:Tab",
    "Input.dispatchKeyEvent:keyDown: ",
    "Input.dispatchKeyEvent:keyUp: ",
  ]);
  assert.deepEqual(sent.at(-1), ["Runtime.evaluate", { expression: `window.${KEY_DONE}?.(7, null)` }]);

  sent.length = 0;
  await pressKeys(send, JSON.stringify({ id: 8, keys: ["Tab", "F13"] }));
  assert.equal(sent.length, 1, "nothing is pressed when one key in the list is unknown");
  assert.match(sent[0][1].expression, /^window\.__regressionKeysDone\?\.\(8, "Unknown key \\"F13\\""\)$/);

  sent.length = 0;
  await pressKeys(async (method, params) => {
    sent.push([method, params]);
    if (method === "Input.dispatchKeyEvent") throw new Error("pipe closed");
  }, JSON.stringify({ id: 9, keys: ["Tab"] }));
  assert.equal(sent.at(-1)[1].expression, `window.${KEY_DONE}?.(9, "pipe closed")`);
});
