import assert from "node:assert/strict";
import test from "node:test";
import { defaultPageSize, islandPageSize, pageSizeKey, panelSizeForSettings, widestPageWidth } from "../../../src/desktop/ui/windows/island/pageSize.ts";

const defaults = { panelWidth: 800, maxPanelHeight: 320, pageSizes: {} };

test("pages use the base panel width and height unless they have a taller page default", () => {
  for (const page of ["panel:fuyu", "music", "plugin:weather", "qq"]) {
    assert.deepEqual(islandPageSize(defaults, page), { width: 800, height: 320 }, page);
  }
  assert.deepEqual(defaultPageSize({ panelWidth: 1400, maxPanelHeight: 900 }), { width: 1400, height: 900 });
});

test("built-in list and official plugin pages use their default heights and follow panel sliders", () => {
  const expected = [
    ["agents", 427],
    ["clipboard", 508],
    ["todo", 381],
    ["calendar", 395],
    ["@fuyu/github-issues", 412],
    ["@fuyu/system-monitor", 410],
    ["@fuyu/stock", 382],
  ];
  for (const [page, height] of expected) {
    assert.deepEqual(islandPageSize(defaults, page), { width: 800, height }, page);
  }
  assert.deepEqual(islandPageSize({ panelWidth: 920, maxPanelHeight: 360, pageSizes: {} }, "agents"), { width: 920, height: 467 });
  assert.deepEqual(islandPageSize({ panelWidth: 800, maxPanelHeight: 240, pageSizes: {} }, "todo"), { width: 800, height: 301 });
});

test("the Fuyu page follows the panel size both wider and narrower than six columns", () => {
  assert.deepEqual(islandPageSize({ panelWidth: 1400, maxPanelHeight: 900, pageSizes: {} }, "panel:fuyu"), { width: 1400, height: 900 });
  assert.deepEqual(islandPageSize({ panelWidth: 480, maxPanelHeight: 320, pageSizes: {} }, "panel:fuyu"), { width: 480, height: 320 });
});

test("a size dragged on the island wins over the page default", () => {
  const settings = { ...defaults, pageSizes: { todo: { width: 1000, height: 300 } } };
  assert.deepEqual(islandPageSize(settings, "todo"), { width: 1000, height: 300 });
  assert.deepEqual(islandPageSize(settings, "calendar"), { width: 800, height: 395 });
  assert.deepEqual(islandPageSize({ ...defaults, pageSizes: {} }, "constructor"), { width: 800, height: 320 }, "page ids never read the prototype");
});

test("the widest page is the widest dragged size or the panel width, whichever is larger", () => {
  assert.equal(widestPageWidth(defaults), 800);
  assert.equal(widestPageWidth({ ...defaults, pageSizes: { "panel:fuyu": { width: 820, height: 329 }, todo: { width: 640, height: 300 } } }), 820);
  assert.equal(widestPageWidth({ ...defaults, pageSizes: { todo: { width: 640, height: 300 } } }), 800, "pages without their own size still use the panel width");
});

test("when sharePageSize is enabled, regular pages read and write the Home panel size while retaining their saved independent sizes", () => {
  const saved = {
    ...defaults,
    pageSizes: {
      "panel:fuyu": { width: 1051, height: 320 },
      agents: { width: 680, height: 520 },
      todo: { width: 700, height: 360 },
    },
  };
  const shared = { ...saved, sharePageSize: true };
  assert.equal(pageSizeKey(shared, "agents"), "panel:fuyu");
  assert.equal(pageSizeKey({ sharePageSize: false }, "agents"), "agents");
  assert.deepEqual(islandPageSize(shared, "agents"), { width: 1051, height: 320 });
  for (const page of ["panel:fuyu", "calendar", "clipboard", "todo", "qq", "music", "@fuyu/stock", "@fuyu/system-monitor", "plugin:weather"]) {
    assert.deepEqual(islandPageSize(shared, page), { width: 1051, height: 320 }, page);
  }
  assert.deepEqual(panelSizeForSettings(shared), { width: 1051, height: 320 });
  assert.equal(widestPageWidth(shared), 1051);
  const restored = { ...saved, sharePageSize: false };
  assert.deepEqual(islandPageSize(restored, "agents"), { width: 680, height: 520 });
  assert.deepEqual(islandPageSize(restored, "todo"), { width: 700, height: 360 });
});
