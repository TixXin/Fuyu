import assert from "node:assert/strict";
import { test } from "node:test";
import { keepImeKeysFromApp } from "../../../src/desktop/ui/lib/imeKey.ts";

test("only Enter and Escape that belong to an input method are kept from the app", () => {
  const target = new EventTarget();
  const reached = [];
  keepImeKeysFromApp(target);
  target.addEventListener("keydown", ({ key, keyCode }) => reached.push(`${key} ${keyCode}`));
  const press = (key, keyCode, isComposing = false) => target.dispatchEvent(Object.assign(new Event("keydown", { cancelable: true }), { key, keyCode, isComposing }));
  assert.equal(press("Enter", 229), true, "the input method still gets the key");
  press("Enter", 13, true);
  press("Escape", 229);
  assert.deepEqual(reached, []);
  press("Enter", 13);
  press("Escape", 27);
  press("ArrowDown", 229);
  press("a", 229);
  assert.deepEqual(reached, ["Enter 13", "Escape 27", "ArrowDown 229", "a 229"]);
});
