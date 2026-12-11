import assert from "node:assert/strict";
import test from "node:test";
import { compare, scanSource } from "../../../scripts/check/check-a11y.mjs";

test("flags icon-only buttons without aria-label while allowing labeled or decorative stepper buttons", () => {
  const source = `
    export function Demo() {
      return (
        <div>
          <button type="button"><X size={14} /></button>
          <button type="button" aria-label="Close"><X size={14} /></button>
          <button type="button" tabIndex={-1} aria-hidden="true"><Minus size={13} /></button>
          <button type="button"><Check size={14} /><span>Save</span></button>
        </div>
      );
    }
  `;
  const hits = scanSource("src/demo/Buttons.tsx", source);
  assert.deepEqual(hits.map((hit) => hit.kind), ["icon-button-no-label"]);
});

test("flags sliders and switches missing required ARIA semantics", () => {
  const source = `
    export function Controls({ on, val }: { on: boolean; val: number }) {
      return (
        <div>
          <input type="range" min={0} max={100} value={val} />
          <input type="range" aria-label="Volume" min={0} max={100} value={val} />
          <div role="slider" aria-label="Zoom" />
          <div role="slider" aria-label="Zoom" aria-valuenow={val} />
          <button type="button" role="switch">Off</button>
          <button type="button" role="switch" aria-checked={on}>On</button>
        </div>
      );
    }
  `;
  const hits = scanSource("src/demo/Controls.tsx", source);
  assert.deepEqual(
    hits.map((hit) => hit.kind),
    ["slider-missing-aria", "slider-missing-aria", "switch-missing-aria"],
  );
});

test("flags CSS files that suppress outline without defining a :focus-visible ring", () => {
  const bad = `.btn { outline: none; }`;
  const good = `.btn { outline: none; } .btn:focus-visible { outline: 2px solid var(--color-focus-ring); }`;
  assert.deepEqual(scanSource("src/demo/bad.css", bad).map((hit) => hit.kind), ["css-no-focus-visible"]);
  assert.deepEqual(scanSource("src/demo/good.css", good), []);
});

test("compare enforces a shrink-only allowlist", () => {
  assert.deepEqual(compare({}, {}), []);
  assert.equal(compare({ a: 1 }, {}).length, 1);
  assert.equal(compare({ a: 2 }, { a: 1 }).length, 1);
  assert.equal(compare({ a: 1 }, { a: 2 }).length, 1);
  assert.equal(compare({}, { a: 1 }).length, 1);
});
