import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { METHODS, normalizeSettings } from "../../../plugins/v3/official/stock/src/model.ts";
import { loadWindowPart } from "./windowPart.mjs";

const STOCK = { id: "1.600519", code: "600519", name: "贵州茅台", kind: "沪A" };

function answers(state) {
  let at = 1;
  const fresh = () => ({ ...state, trends: { ...state.trends }, at: ++at });
  return { [METHODS.getState]: fresh, [METHODS.getTrend]: fresh, [METHODS.refresh]: fresh };
}

const base = {
  settings: normalizeSettings({ stocks: [STOCK], refreshOnOpen: false }),
  quotes: { [STOCK.id]: { id: STOCK.id, price: 1464.73, change: -10.11, percent: -0.69, time: null } },
  trends: {},
  status: "offline",
  source: null,
  updatedAt: 1000,
  nextAt: null,
  loading: false,
};

const trendCalls = (view) => view.calls.filter((call) => call.method === METHODS.getTrend).length;

for (const [slot, props] of [["island.page/v1", {}], ["island.widget/v1", { width: 232, height: 120 }]]) {
  test(`${slot}: a trend that cannot be read is asked for once per quote update, not in a loop`, async (t) => {
    const view = await renderSlot(await loadWindowPart("stock", "island.tsx"), { slot, props, calls: answers(base) });
    t.after(() => view.unmount());
    assert.equal(trendCalls(view), 1);
    await view.emit("state", { ...base, status: "live", updatedAt: 2000, at: 1e6 });
    assert.equal(trendCalls(view), 2, "the next successful quote update tries again");
  });
}
