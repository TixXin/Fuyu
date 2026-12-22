import { act, createElement, useLayoutEffect } from "react";
import { createRoot } from "react-dom/client";
import { emit, listen } from "@tauri-apps/api/event";
import { defaultDesktopWidgetItems } from "../../../src/desktop/ui/features/desktop-widgets/layout";
import { saveDesktopWidgetsSettings, useDesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/storage";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { useDesktopWidgetsBridge } from "../../../src/desktop/ui/features/plugin-kernel/desktopWidgetsBridge";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { until } from "../shared/pollUntil";
import { desktopMonitors, desktopWidgetsCalls } from "../shared/settingsMocks";

function desktopGroup() {
  return [...document.querySelectorAll<HTMLElement>(".settings-group")].find(
    (group) => group.querySelector(".settings-group__title")?.textContent === "桌面组件",
  );
}

function rowInGroup(title: string) {
  return [...(desktopGroup()?.querySelectorAll<HTMLElement>(".settings-row") ?? [])].find(
    (row) => row.querySelector(".settings-row__title")?.textContent === title,
  );
}

function storedDesktopWidgets(): DesktopWidgetsSettings {
  return JSON.parse(localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY) ?? "{}") as DesktopWidgetsSettings;
}

async function checkPlacedOnDisplaysOfThatMoment(check: (condition: unknown, message: string) => void, pin: (pluginId: string) => void) {
  const displays = desktopMonitors.value;
  const [main, ...others] = displays;
  const todosX = () => storedDesktopWidgets().widgets.find((item) => item.id === "todos")?.x;
  const start = (enabled: boolean) => act(async () => {
    saveDesktopWidgetsSettings({ ...storedDesktopWidgets(), enabled, monitorKey: null, widgets: defaultDesktopWidgetItems() });
  });
  desktopMonitors.value = [{ ...main, scaleFactor: 1, workWidth: 1920, workHeight: 1032 }, ...others];
  await start(false);
  await act(async () => { pin("@fuyu/weather"); });
  await until(() => storedDesktopWidgets().widgets.some((item) => item.id === "weather"));
  const pinned = todosX();
  await start(false);
  await until(() => !rowInGroup("恢复默认排布"));
  await act(async () => { rowInGroup("在桌面上显示组件")!.querySelector<HTMLInputElement>("input[type='checkbox']")!.click(); });
  await until(() => todosX() === 1568);
  const switchedOn = todosX();
  await start(true);
  await until(() => Boolean(rowInGroup("恢复默认排布")));
  await act(async () => { rowInGroup("恢复默认排布")!.querySelector<HTMLButtonElement>("button")!.click(); });
  await until(() => todosX() === 1568);
  const reset = todosX();
  desktopMonitors.value = displays;
  check(pinned === 1568, `Putting a plugin on a desktop that was off moves the starter widgets to the right edge too (${pinned})`);
  check(switchedOn === 1568, `Switching the desktop on goes by the displays of that moment (${switchedOn})`);
  check(reset === 1568, `Resetting the layout goes by the displays of that moment (${reset})`);
}

export async function checkDesktopWidgetsSettings(
  check: (condition: unknown, message: string) => void,
  openPage: (category: SettingsCategory) => Promise<void>,
) {
  await openPage("appearance");
  await until(() => Boolean(desktopGroup()));
  const enableToggle = rowInGroup("在桌面上显示组件")?.querySelector<HTMLInputElement>("input[type='checkbox']");
  const offRow = rowInGroup("桌面组件已关闭");
  const enableButton = offRow?.querySelector<HTMLButtonElement>("button");
  check(
    Boolean(enableToggle) && enableToggle!.checked === false && !rowInGroup("卡片不透明度") && Boolean(offRow) && Boolean(enableButton),
    "Desktop widgets starts off by default in Appearance with an off notice and one-click enable button",
  );

  desktopWidgetsCalls.length = 0;
  try {
    await act(async () => { enableButton!.click(); });
    await until(() => Boolean(rowInGroup("卡片不透明度") && rowInGroup("锁定桌面位置") && !rowInGroup("桌面组件已关闭") && desktopWidgetsCalls.some((call) => call.enabled === true)));
    check(
      storedDesktopWidgets().enabled === true
        && desktopWidgetsCalls.some((call) => call.enabled === true)
        && Boolean(rowInGroup("今天的待办") && rowInGroup("天气") && rowInGroup("系统监控")),
      "Enabling desktop widgets via the off-state button persists state, invokes set_desktop_widgets_enabled, and shows starter widget toggles",
    );

    const monitorTrigger = rowInGroup("显示屏幕")?.querySelector<HTMLButtonElement>(".select-control__trigger");
    if (monitorTrigger) {
      await act(async () => { monitorTrigger.click(); });
      const secondary = [...document.querySelectorAll<HTMLButtonElement>(".select-control__option")].find((btn) =>
        btn.textContent?.includes("DISPLAY2"),
      );
      check(Boolean(secondary), "Target display picker lists secondary monitors");
      await act(async () => { secondary!.click(); });
      check(
        storedDesktopWidgets().monitorKey === "1920,0:2560x1440"
          && desktopWidgetsCalls.some((call) => call.enabled && call.monitorKey === "1920,0:2560x1440"),
        "Switching target display saves monitorKey and notifies native desktop widgets",
      );
    }

    const weatherToggle = rowInGroup("天气")?.querySelector<HTMLInputElement>("input[type='checkbox']");
    await act(async () => { weatherToggle!.click(); });
    check(
      storedDesktopWidgets().widgets.some((item) => item.id === "weather"),
      "Toggling a starter widget adds it to fuyu-desktop-widgets",
    );

    const switchOnWeather = async (widgets: DesktopWidgetsSettings["widgets"]) => {
      await act(async () => { saveDesktopWidgetsSettings({ ...storedDesktopWidgets(), monitorKey: null, widgets }); });
      await act(async () => { rowInGroup("天气")!.querySelector<HTMLInputElement>("input[type='checkbox']")!.click(); });
    };
    await switchOnWeather([]);
    const added = storedDesktopWidgets().widgets.find((item) => item.id === "weather")!;
    const occupied: DesktopWidgetsSettings["widgets"] = [{ id: "todos", size: added.size, x: added.x, y: added.y, monitorKey: "0,0:1920x1080" }];
    const placedApart = () => {
      const weather = storedDesktopWidgets().widgets.find((item) => item.id === "weather");
      return Boolean(weather) && (weather!.x !== added.x || weather!.y !== added.y);
    };
    const [mainDisplay, secondDisplay] = desktopMonitors.value;
    desktopMonitors.value = [{ ...mainDisplay, scaleFactor: 1, workWidth: 1920, workHeight: 1032 }, secondDisplay];
    await switchOnWeather([]);
    desktopMonitors.value = [mainDisplay, secondDisplay];
    const wide = storedDesktopWidgets().widgets.find((item) => item.id === "weather")!;
    check(wide.x - added.x === 640, "A widget switched on in settings goes to the right edge of the display it lands on, at any scaling");
    await switchOnWeather(occupied);
    check(placedApart(), "A widget switched on in settings is not placed on top of one already on the main display");
    await act(async () => { saveDesktopWidgetsSettings({ ...storedDesktopWidgets(), widgets: occupied }); });
    const probe = createRoot(document.createElement("div"));
    let pin: ((pluginId: string) => void) | null = null;
    let pinned: readonly string[] = [];
    const Probe = () => {
      const bridge = useDesktopWidgetsBridge();
      pin = bridge.pinPlugin;
      pinned = bridge.pluginIds;
      return null;
    };
    await act(async () => { probe.render(createElement(Probe)); });
    await act(async () => { pin!("@fuyu/weather"); });
    await until(() => storedDesktopWidgets().widgets.some((item) => item.id === "weather"));
    check(placedApart(), "A widget pinned from a plugin page is not placed on top of one already on the main display");

    const clock = "@fuyu/world-clock";
    const clockWidgets = ["world-clock-desktop", "world-clock-strip"].map((id) => ({ id, owner: clock, name: id, plugin: "世界时钟", sizes: ["m"] }));
    const report = () => emit("plugin-bar-usage-report", { id: 1, collapsed: false, barWidth: null, items: [], desktopWidgets: clockWidgets });
    const stopReporting = await listen("plugin-bar-usage-request", () => { void report(); });
    const clockToggle = (title: string) => rowInGroup(title)?.querySelector<HTMLInputElement>("input[type='checkbox']");
    await act(async () => { await report(); });
    await until(() => Boolean(clockToggle("world-clock-desktop")));
    await act(async () => { saveDesktopWidgetsSettings({ ...storedDesktopWidgets(), widgets: [] }); });
    await act(async () => { pin!(clock); });
    await until(() => storedDesktopWidgets().widgets.length === 1);
    await until(() => clockToggle("world-clock-desktop")?.checked === true);
    check(
      storedDesktopWidgets().widgets[0].id === "world-clock-desktop"
        && storedDesktopWidgets().widgets[0].pluginId === clock
        && clockToggle("world-clock-strip")?.checked === false
        && pinned.includes(clock),
      "Putting a plugin on the desktop stores the first widget it registered, and its page and switch both show it",
    );
    await act(async () => { saveDesktopWidgetsSettings({ ...storedDesktopWidgets(), widgets: [{ id: clock, pluginId: clock, size: "m", x: 64, y: 96 }] }); });
    check(clockToggle("world-clock-desktop")?.checked === true && pinned.includes(clock), "A card stored under the package name shows as on");
    await act(async () => { pin!(clock); });
    await until(() => storedDesktopWidgets().widgets[0]?.widgetId === "world-clock-desktop");
    check(
      storedDesktopWidgets().widgets.length === 1 && storedDesktopWidgets().widgets[0].x === 64,
      "Putting it on the desktop again repairs that card in place and adds no second one",
    );
    await act(async () => { clockToggle("world-clock-desktop")!.click(); });
    check(storedDesktopWidgets().widgets.length === 0, "Switching a repaired card off removes it");
    stopReporting();
    await checkPlacedOnDisplaysOfThatMoment(check, pin!);
    await act(async () => { probe.unmount(); });

    const monitors = desktopMonitors.value;
    desktopMonitors.value = [{ ...monitors[1], isPrimary: true }];
    await switchOnWeather([{ ...occupied[0], monitorKey: monitors[1].key }]);
    desktopMonitors.value = monitors;
    check(placedApart(), "A widget switched on after the displays changed goes by the displays of that moment");

    await act(async () => { saveDesktopWidgetsSettings({ ...storedDesktopWidgets(), widgets: [] }); });
    const page = createRoot(document.createElement("div"));
    let seen: string[] = [];
    const Page = () => {
      seen = useDesktopWidgetsSettings().settings.widgets.map((item) => item.id);
      useLayoutEffect(() => { saveDesktopWidgetsSettings({ ...storedDesktopWidgets(), widgets: occupied }); }, []);
      return null;
    };
    await act(async () => { page.render(createElement(Page)); });
    check(seen.join() === "todos", "A widget added while the page is still opening shows up on it");
    await act(async () => { page.unmount(); });

    const lockToggle = rowInGroup("锁定桌面位置")?.querySelector<HTMLInputElement>("input[type='checkbox']");
    await act(async () => { lockToggle!.click(); });
    check(storedDesktopWidgets().locked === true, "Toggling position lock saves locked=true");

    const rows = [...(desktopGroup()?.querySelectorAll<HTMLElement>(".settings-row") ?? [])];
    check(
      rows.length >= 9 && rows.every((row) => row.scrollWidth <= row.clientWidth + 1),
      "Desktop widgets settings rows fit cleanly without horizontal overflow",
    );
  } finally {
    const toggle = rowInGroup("在桌面上显示组件")?.querySelector<HTMLInputElement>("input[type='checkbox']");
    if (toggle?.checked) {
      await act(async () => { toggle.click(); });
    }
    localStorage.removeItem(DESKTOP_WIDGETS_STORAGE_KEY);
  }
}
