import assert from "node:assert/strict";
import test from "node:test";
import "./islandPageSlot.mjs";
import { pageSlot } from "../../../src/desktop/ui/windows/island/slots/pageSlot.ts";
import { placeIslandPage } from "../../../src/desktop/ui/lib/settings/islandPages.ts";
import { cycleShortcutPage, headerDotPages, pageForAltDigit, pageShortcutOrder, resolveIslandPage } from "../../../src/desktop/ui/windows/island/features.ts";
import { shouldRemoveDormantPlaceholder } from "../../../src/desktop/ui/features/plugin-kernel/dormantSlots.ts";
import { selectIslandPageEntries } from "../../../src/desktop/ui/features/plugin-kernel/islandPageRequest.ts";
import { localizedTitle, packageLabel } from "../../../src/desktop/ui/features/plugin-kernel/slotTitle.ts";
import { pluginNames, updatePluginNames } from "../../../src/desktop/ui/features/plugin-kernel/pluginNames.ts";

const every = { agents: true, todo: true, calendar: true, music: true, clipboard: true, shelf: true, screenshots: true, timer: true, qq: true, wechat: false, qqMail: false, translation: true };
const View = () => null;

function withPluginPages(pages, run) {
  const removers = pages.map(({ owner, ...item }) => pageSlot.registry.add(pageSlot.name, { component: View, ...item }, owner, { external: true }));
  try {
    run();
  } finally {
    for (const remove of removers) remove();
  }
}

test("a plugin's island page joins the header after the built-in dots, unless it opts out", () => {
  withPluginPages([
    { id: "world-clock", owner: "@fuyu/world-clock", title: { "zh-CN": "世界时钟", en: "World Clock" } },
    { id: "@fuyu/github-issues", owner: "@fuyu/github-issues" },
    { id: "quiet", owner: "@acme/quiet", headerDot: false },
  ], () => {
    const dots = headerDotPages(pageSlot.items(), every).map((item) => item.id);
    assert.deepEqual(dots, ["todo", "music", "calendar", "clipboard", "shelf", "screenshots", "timer", "@fuyu/github-issues", "world-clock"]);
    assert.equal(resolveIslandPage("world-clock", every), "world-clock");
  });
});

test("plugin island tabs keep the same order regardless of module load completion order while honoring user layout", () => {
  const sample = [
    { id: "weather", owner: "@fuyu/weather" },
    { id: "clock-a", owner: "@fuyu/clock" },
    { id: "clock-b", owner: "@fuyu/clock" },
    { id: "alarm", owner: "@fuyu/alarm" },
  ];
  let firstDots = [];
  let firstShortcuts = [];
  withPluginPages(sample, () => {
    firstDots = headerDotPages(pageSlot.items(), every).map((item) => item.id);
    firstShortcuts = pageShortcutOrder(every);
  });
  withPluginPages([sample[3], sample[1], sample[0], sample[2]], () => {
    assert.deepEqual(headerDotPages(pageSlot.items(), every).map((item) => item.id), firstDots);
    assert.deepEqual(pageShortcutOrder(every), firstShortcuts);
    assert.deepEqual(firstDots.slice(-4), ["alarm", "clock-a", "clock-b", "weather"]);
    let layout = placeIslandPage({ order: [], hidden: [] }, firstDots, "weather", "todo");
    layout = placeIslandPage(layout, firstDots, "clock-b", "clock-a");
    const custom = { ...every, pageLayout: layout };
    assert.equal(headerDotPages(pageSlot.items(), custom)[0].id, "weather");
    const customIds = headerDotPages(pageSlot.items(), custom).map((item) => item.id);
    assert.ok(customIds.indexOf("clock-b") < customIds.indexOf("clock-a"));
  });
});

test("page shortcuts reach plugin pages in header order, before the bell, and plugins cannot jump ahead of built-in pages", () => {
  withPluginPages([
    { id: "late", owner: "@acme/late" },
    { id: "eager", owner: "@acme/eager", shortcutOrder: -5 },
  ], () => {
    const order = pageShortcutOrder(every);
    assert.deepEqual(order, ["agents", "todo", "music", "calendar", "clipboard", "shelf", "screenshots", "timer", "eager", "late", "qq", "translation"]);
    assert.equal(cycleShortcutPage(every, "timer", 1), "eager");
    const fewer = { ...every, music: false, calendar: false, clipboard: false, shelf: false, screenshots: false, timer: false };
    assert.equal(pageForAltDigit(fewer, 3), "eager");
    assert.equal(pageForAltDigit(fewer, 4), "late");
  });
});

test("a plugin page whose enabled() throws stays out instead of breaking the header", () => {
  withPluginPages([{ id: "broken", owner: "@acme/broken", enabled: () => { throw new Error("nope"); } }], () => {
    assert.equal(headerDotPages(pageSlot.items(), every).some((item) => item.id === "broken"), false);
    assert.equal(pageShortcutOrder(every).includes("broken"), false);
  });
});

test("page titles follow the interface language and fall back sensibly", () => {
  const title = { "zh-CN": "世界时钟", en: "World Clock" };
  assert.equal(localizedTitle(title, "zh-CN"), "世界时钟");
  assert.equal(localizedTitle(title, "en"), "World Clock");
  assert.equal(localizedTitle({ en: "Only English" }, "zh-CN"), "Only English");
  assert.equal(localizedTitle({ ja: "時計" }, "en"), "時計");
  assert.equal(localizedTitle("  Plain  ", "en"), "Plain");
  for (const empty of [undefined, null, "", "   ", { en: "  " }, ["x"], 42]) assert.equal(localizedTitle(empty, "en"), null);
  assert.equal(packageLabel("@fuyu/github-issues"), "github-issues");
  assert.equal(packageLabel("hello"), "hello");
});

test("plugin display names come from the host's status list and ignore entries without one", () => {
  updatePluginNames([{ id: "@fuyu/world-clock", displayName: { en: "World Clock" } }, { id: "@acme/nameless" }, { displayName: "no id" }]);
  assert.deepEqual([...pluginNames().keys()], ["@fuyu/world-clock"]);
  const before = pluginNames();
  updatePluginNames([{ id: "@fuyu/world-clock", displayName: { en: "World Clock" } }]);
  assert.equal(pluginNames(), before, "an unchanged list keeps the same map, so the header does not re-render");
  updatePluginNames([]);
  assert.equal(pluginNames().size, 0);
});

test("when a dormant plugin wakes up under a different page id, resolveIslandPage follows its owner instead of falling back to another page", () => {
  const removeOther = pageSlot.registry.add(
    pageSlot.name,
    { id: "world-clock", component: View, title: { "zh-CN": "世界时钟", en: "World Clock" } },
    "@fuyu/world-clock",
    { external: true },
  );
  const removePlaceholder = pageSlot.registry.add(
    pageSlot.name,
    { id: "@fuyu/calculator", component: View, title: { "zh-CN": "全能计算器", en: "Calculator" } },
    "@fuyu/calculator",
    { external: true },
  );
  let removeReal = () => {};
  try {
    assert.equal(resolveIslandPage("@fuyu/calculator", every), "@fuyu/calculator");
    removeReal = pageSlot.registry.add(
      pageSlot.name,
      { id: "calculator", component: View, title: { "zh-CN": "全能计算器", en: "Calculator" } },
      "@fuyu/calculator",
      { external: true },
    );
    removePlaceholder();
    assert.equal(resolveIslandPage("@fuyu/calculator", every), "calculator");
    assert.equal(resolveIslandPage("@fuyu/missing", every), "world-clock");
    assert.deepEqual(
      selectIslandPageEntries(pageSlot.items(), "@fuyu/calculator").map((item) => item.id),
      ["calculator"],
    );
  } finally {
    removeOther();
    removePlaceholder();
    removeReal();
  }
});

test("dormant page placeholders stay mounted while waking and while island client bundle loads, then clear once real item or settled state arrives", () => {
  const client = { id: "@fuyu/calculator#island", plugin: "@fuyu/calculator", window: "island", path: "island.js", version: "1" };
  assert.equal(
    shouldRemoveDormantPlaceholder({ wanted: false, hasRealItem: false, waking: true, activeClients: [], loaderStatus: new Map(), plugin: "@fuyu/calculator" }),
    false,
  );
  assert.equal(
    shouldRemoveDormantPlaceholder({
      wanted: false,
      hasRealItem: false,
      waking: false,
      activeClients: [client],
      loaderStatus: new Map([[client.id, { plugin: client.plugin, state: "loading" }]]),
      plugin: "@fuyu/calculator",
    }),
    false,
  );
  assert.equal(
    shouldRemoveDormantPlaceholder({ wanted: false, hasRealItem: true, waking: true, activeClients: [client], loaderStatus: new Map(), plugin: "@fuyu/calculator" }),
    true,
  );
  assert.equal(
    shouldRemoveDormantPlaceholder({
      wanted: false,
      hasRealItem: false,
      waking: false,
      activeClients: [client],
      loaderStatus: new Map([[client.id, { plugin: client.plugin, state: "failed" }]]),
      plugin: "@fuyu/calculator",
    }),
    true,
  );
  assert.equal(
    shouldRemoveDormantPlaceholder({ wanted: false, hasRealItem: false, waking: false, activeClients: [], loaderStatus: new Map(), plugin: "@fuyu/calculator" }),
    true,
  );
});
