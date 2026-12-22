import assert from "node:assert/strict";
import test from "node:test";
import { applyLevelChange, createLevelHold } from "../../../src/desktop/ui/features/system-levels/plugin/levelHold.ts";

const levels = { volume: 0.6, muted: false, brightness: 0.5, brightnessSettable: true };
const held = { held: () => true };
const free = { held: () => false };

test("a report that arrives while the volume is held keeps the shown level but still says whether it is muted", () => {
  const next = applyLevelChange(levels, { kind: "volume", level: 0.2, muted: true }, held, free);
  assert.deepEqual(next, { ...levels, muted: true });
  assert.deepEqual(applyLevelChange(next, { kind: "volume", level: 0.2, muted: false }, free, free), { ...levels, volume: 0.2 });
});

test("setting the computer clock back does not keep reports ignored", (t) => {
  const wall = Date.now();
  t.mock.method(Date, "now", () => wall);
  let elapsed = 1000;
  t.mock.method(performance, "now", () => elapsed);
  const hold = createLevelHold(300);
  hold.touch();
  assert.equal(hold.held(), true);
  Date.now.mock.mockImplementation(() => wall - 3_600_000);
  elapsed += 301;
  assert.equal(hold.held(), false);
});
