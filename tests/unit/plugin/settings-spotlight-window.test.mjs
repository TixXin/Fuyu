import assert from "node:assert/strict";
import { test } from "node:test";
import { renderSlot } from "../../../packages/plugin-base/src/testing/index.mjs";
import { SLOTS } from "../../../packages/plugin-base/src/protocol.mjs";
import { loadWindowPart } from "./windowPart.mjs";

const SLOT = "settings.layout/v1";
const category = (id, label) => ({ id, label, icon: () => null, group: "basics", available: true, unread: false });

test("opening a result on the current page does not leave the next page scrolled down", async (t) => {
  const focused = [];
  const props = {
    env: { locale: "zh-CN", isMacOS: false },
    categories: [category("general", "通用"), category("appearance", "外观")],
    activeCategory: "general",
    pageTitle: "通用",
    pageWidth: "normal",
    featureSwitches: [],
    whatsNew: { unreadPages: new Set(), markAllRead: () => {} },
    search: () => [{ page: "general", pageLabel: "通用", title: "开机自启" }],
    onSelectCategory: () => {},
    onFocusRow: (page, title) => focused.push([page, title]),
  };
  const view = await renderSlot(await loadWindowPart("settings-spotlight", "settings.tsx"), { slot: SLOT, slotRule: { ...SLOTS[SLOT], experimental: false, surface: "settings" }, props });
  t.after(() => view.unmount());
  const scroll = view.find(".fuyu-sp__scroll");
  await view.input("input", "自启");
  await view.press("input", "Enter");
  assert.deepEqual(focused, [["general", "开机自启"]]);

  scroll.scrollTop = 300;
  await view.rerender({ activeCategory: "appearance", pageTitle: "外观" });
  assert.equal(scroll.scrollTop, 0);

  scroll.scrollTop = 200;
  await view.input("input", "自启");
  await view.press("input", "Enter");
  scroll.scrollTop = 120;
  await view.rerender({ activeCategory: "general", pageTitle: "通用" });
  assert.equal(scroll.scrollTop, 120, "a result on another page keeps the row in view");
});
