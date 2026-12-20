import assert from "node:assert/strict";
import test from "node:test";
import { dispatchPassiveClick, mapPassiveClickPoint } from "../../../src/desktop/ui/windows/clipboard/passiveClick.ts";

test("mapPassiveClickPoint scales physical client coordinates into CSS viewport coordinates", () => {
  assert.deepEqual(
    mapPassiveClickPoint(
      { clientX: 285, clientY: 168, clientWidth: 570, clientHeight: 840, shiftKey: false, ctrlKey: false, altKey: false },
      380,
      560,
    ),
    { x: 190, y: 112 },
  );
  assert.equal(
    mapPassiveClickPoint(
      { clientX: -1, clientY: 10, clientWidth: 380, clientHeight: 560, shiftKey: false, ctrlKey: false, altKey: false },
      380,
      560,
    ),
    null,
  );
  assert.equal(
    mapPassiveClickPoint(
      { clientX: 380, clientY: 10, clientWidth: 380, clientHeight: 560, shiftKey: false, ctrlKey: false, altKey: false },
      380,
      560,
    ),
    null,
  );
  assert.deepEqual(
    mapPassiveClickPoint(
      { clientX: 379, clientY: 559, clientWidth: 380, clientHeight: 560, shiftKey: false, ctrlKey: false, altKey: false },
      380,
      560,
    ),
    { x: 379, y: 559 },
  );
  assert.equal(
    mapPassiveClickPoint(
      { clientX: 10, clientY: 560, clientWidth: 380, clientHeight: 560, shiftKey: false, ctrlKey: false, altKey: false },
      380,
      560,
    ),
    null,
  );
  assert.equal(
    mapPassiveClickPoint(
      { clientX: 10, clientY: 10, clientWidth: 380, clientHeight: 560, shiftKey: false, ctrlKey: false, altKey: false },
      0,
      560,
    ),
    null,
  );
  assert.equal(
    mapPassiveClickPoint(
      { clientX: 10, clientY: 10, clientWidth: 0, clientHeight: 560, shiftKey: false, ctrlKey: false, altKey: false },
      380,
      560,
    ),
    null,
  );
});

test("dispatchPassiveClick fires a bubbling click without focusing the target or activating inputs", () => {
  const dispatched = [];
  let focusCalls = 0;

  class FakeMouseEvent {
    constructor(type, init) {
      this.type = type;
      this.init = init;
    }
  }

  const buttonTarget = {
    tagName: "SPAN",
    closest(selector) {
      return selector.includes("input") ? null : buttonTarget;
    },
    focus() {
      focusCalls += 1;
    },
    dispatchEvent(event) {
      dispatched.push(event);
      return true;
    },
  };

  const inputTarget = {
    tagName: "INPUT",
    closest(selector) {
      return selector.includes("input") ? inputTarget : null;
    },
    focus() {
      focusCalls += 1;
    },
    dispatchEvent(event) {
      dispatched.push(event);
      return true;
    },
  };

  let hit = buttonTarget;
  const fakeWindow = { innerWidth: 380, innerHeight: 560, MouseEvent: FakeMouseEvent };
  const fakeDocument = {
    elementFromPoint(x, y) {
      this.lastPoint = { x, y };
      return hit;
    },
  };

  const clicked = dispatchPassiveClick(fakeDocument, fakeWindow, {
    clientX: 190,
    clientY: 280,
    clientWidth: 380,
    clientHeight: 560,
    shiftKey: true,
    ctrlKey: false,
    altKey: true,
  });

  assert.equal(clicked, true);
  assert.deepEqual(fakeDocument.lastPoint, { x: 190, y: 280 });
  assert.equal(focusCalls, 0);
  assert.equal(dispatched.length, 1);
  assert.equal(dispatched[0].type, "click");
  assert.equal(dispatched[0].init.bubbles, true);
  assert.equal(dispatched[0].init.cancelable, true);
  assert.equal(dispatched[0].init.clientX, 190);
  assert.equal(dispatched[0].init.clientY, 280);
  assert.equal(dispatched[0].init.button, 0);
  assert.equal(dispatched[0].init.shiftKey, true);
  assert.equal(dispatched[0].init.ctrlKey, false);
  assert.equal(dispatched[0].init.altKey, true);

  hit = inputTarget;
  const skipped = dispatchPassiveClick(fakeDocument, fakeWindow, {
    clientX: 100,
    clientY: 40,
    clientWidth: 380,
    clientHeight: 560,
    shiftKey: false,
    ctrlKey: false,
    altKey: false,
  });
  assert.equal(skipped, false);
  assert.equal(focusCalls, 0);
  assert.equal(dispatched.length, 1);

  const editableChild = {
    tagName: "SPAN",
    closest(selector) {
      return selector.includes("contenteditable") ? editableChild : null;
    },
    dispatchEvent(event) {
      dispatched.push(event);
      return true;
    },
  };
  hit = editableChild;
  assert.equal(
    dispatchPassiveClick(fakeDocument, fakeWindow, {
      clientX: 100,
      clientY: 40,
      clientWidth: 380,
      clientHeight: 560,
      shiftKey: false,
      ctrlKey: false,
      altKey: false,
    }),
    false,
  );

  hit = null;
  assert.equal(
    dispatchPassiveClick(fakeDocument, fakeWindow, {
      clientX: 100,
      clientY: 40,
      clientWidth: 380,
      clientHeight: 560,
      shiftKey: false,
      ctrlKey: false,
      altKey: false,
    }),
    false,
  );
  assert.equal(dispatched.length, 1);
});
