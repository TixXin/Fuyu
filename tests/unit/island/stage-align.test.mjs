import assert from "node:assert/strict";
import test from "node:test";
import {
  resolveShellBoxInStage,
  stageAlignVariables,
  STAGE_ALIGN_VARIABLE_NAMES,
} from "../../../src/desktop/ui/windows/island/stageAlign.ts";

test("right-docked top island keeps collapsed shell at original spot and clamps expanded shell to work area right edge", () => {
  const stageWidth = 828;
  const stageScreenX = 1106;
  const align = {
    anchorX: 220,
    anchorY: 0,
    workLeft: -1106,
    workTop: 0,
    workWidth: 1920,
    workHeight: 1040,
    clampX: true,
    clampY: false,
  };

  const vars = stageAlignVariables(align);
  assert.equal(vars["--island-anchor-offset-x"], "220px");
  assert.equal(vars["--island-work-left"], "-1106px");
  assert.equal(vars["--island-work-right"], "814px");
  assert.equal(vars["--island-work-width"], "1920px");
  assert.equal(vars["--island-work-height"], "1040px");
  assert.equal(vars["--island-work-top"], undefined);
  assert.equal(vars["--island-work-bottom"], undefined);

  const collapsed = resolveShellBoxInStage({ stageWidth, shellWidth: 340, shellHeight: 38, align });
  assert.equal(stageScreenX + collapsed.left, 1570);
  assert.equal(stageScreenX + collapsed.left + collapsed.width, 1910);

  const expanded = resolveShellBoxInStage({ stageWidth, shellWidth: 800, shellHeight: 320, align });
  assert.equal(stageScreenX + expanded.left, 1120);
  assert.equal(stageScreenX + expanded.left + expanded.width, 1920);

  for (let w = 340; w <= 810; w += 10) {
    const frame = resolveShellBoxInStage({ stageWidth, shellWidth: w, shellHeight: 200, align });
    assert.ok(stageScreenX + frame.left >= 0, `width ${w} left stays inside screen`);
    assert.ok(stageScreenX + frame.left + frame.width <= 1920, `width ${w} right never crosses 1920`);
    assert.equal(frame.width, w);
  }
});

test("left-docked and bottom-free islands clamp smoothly without changing roomy centered islands", () => {
  const centered = resolveShellBoxInStage({
    stageWidth: 828,
    shellWidth: 800,
    shellHeight: 320,
    align: {
      anchorX: 0,
      anchorY: 0,
      workLeft: -546,
      workTop: 0,
      workWidth: 1920,
      workHeight: 1040,
      clampX: true,
      clampY: false,
    },
  });
  assert.equal(centered.left, 14);
  assert.equal(centered.right, 14);
  assert.equal(centered.top, 0);

  const leftEdgeAlign = {
    anchorX: -230,
    anchorY: 0,
    workLeft: 14,
    workTop: 0,
    workWidth: 1920,
    workHeight: 1040,
    clampX: true,
    clampY: false,
  };
  const stageLeftX = -14;
  const colLeft = resolveShellBoxInStage({ stageWidth: 828, shellWidth: 340, shellHeight: 38, align: leftEdgeAlign });
  assert.equal(stageLeftX + colLeft.left, 0);
  const expLeft = resolveShellBoxInStage({ stageWidth: 828, shellWidth: 800, shellHeight: 320, align: leftEdgeAlign });
  assert.equal(stageLeftX + expLeft.left, 0);
  assert.equal(stageLeftX + expLeft.left + expLeft.width, 800);

  const freeBottomAlign = {
    anchorX: 0,
    anchorY: 300,
    workLeft: -546,
    workTop: -550,
    workWidth: 1920,
    workHeight: 1040,
    clampX: true,
    clampY: true,
  };
  const colFree = resolveShellBoxInStage({ stageWidth: 828, shellWidth: 340, shellHeight: 38, align: freeBottomAlign });
  assert.equal(550 + colFree.top, 850);
  const expFree = resolveShellBoxInStage({ stageWidth: 828, shellWidth: 800, shellHeight: 490, align: freeBottomAlign });
  assert.equal(550 + expFree.top, 550);
  assert.equal(550 + expFree.top + expFree.height, 1040);

  assert.deepEqual(stageAlignVariables(null), {});
  assert.equal(STAGE_ALIGN_VARIABLE_NAMES.length, 8);
});
