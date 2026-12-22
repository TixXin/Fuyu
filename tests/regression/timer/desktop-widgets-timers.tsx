import { act } from "react";
import { timersV1 } from "@fuyu/plugin-services";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { provideLocalTimers } from "../../../src/desktop/ui/features/timer/localTimers";
import { TIMERS_KEY } from "../../../src/desktop/ui/features/timer/storage";
import { ensureDesktopBuiltins } from "../../../src/desktop/ui/windows/island/slots/desktopBuiltins";
import { until } from "../shared/pollUntil";

const MINUTE = 60_000;

export async function runDesktopWidgetTimerChecks({
  stage,
  stored,
  check,
}: {
  stage: HTMLElement;
  stored: () => DesktopWidgetsSettings;
  check: (condition: unknown, label: string) => void;
}) {
  const initial = stored();
  const saveWidgets = (widgets: DesktopWidgetsSettings["widgets"]) => act(async () => {
    localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify({ ...initial, widgets }));
    window.dispatchEvent(new StorageEvent("storage", { key: DESKTOP_WIDGETS_STORAGE_KEY }));
  });
  const withTimers = [
    ...initial.widgets,
    { id: "timer", size: "s" as const, x: 384, y: 400 },
    { id: "stopwatch", size: "s" as const, x: 560, y: 400 },
  ];
  const stopService = provideLocalTimers(windowServices);
  const island = windowServices.get(timersV1);
  const inTimer = (selector: string) => stage.querySelector<HTMLElement>(`[data-widget='timer'] ${selector}`);
  const presets = () => inTimer(".timer-widget__presets");
  const countdown = () => inTimer(".timer-widget .island-widget__big")?.textContent ?? "";
  const stopwatch = () => stage.querySelector<HTMLButtonElement>("[data-widget='stopwatch'] .stopwatch-widget__button[data-main]");
  const cancelAll = () => act(async () => {
    for (const timer of (await island.list()).timers) await island.remove({ id: timer.id });
  });

  try {
    await ensureDesktopBuiltins(["timer", "stopwatch"]);
    await act(async () => { await island.start({ kind: "countdown", durationMs: 10 * MINUTE }); });
    await saveWidgets(withTimers);
    await until(() => /^(10:00|09:5\d)$/.test(countdown()));
    check(/^(10:00|09:5\d)$/.test(countdown()), `岛上已经在走的倒计时，桌面计时器卡片一出来就显示（${countdown()}）`);

    await cancelAll();
    await until(() => presets());
    check(presets() && !countdown(), "在岛上取消后，桌面计时器卡片马上停下，回到快捷时长");

    await act(async () => { presets()!.querySelector<HTMLButtonElement>("button")!.click(); });
    await until(() => /^(05:00|04:5\d)$/.test(countdown()));
    check((await island.list()).timers.length === 1, "从桌面卡片点 5 分，开出来的是同一个计时");
    await cancelAll();
    await until(() => presets());
    check(presets() && !countdown(), "从卡片开的倒计时，在岛上取消后卡片也停下");

    await act(async () => { await island.start({ kind: "stopwatch" }); });
    await until(() => stopwatch()?.getAttribute("aria-label") === "暂停");
    check(stopwatch()?.getAttribute("aria-label") === "暂停", "在岛上开秒表，桌面秒表卡片跟着走");
    await act(async () => { await island.pause({ id: (await island.list()).timers[0].id }); });
    await until(() => stopwatch()?.getAttribute("aria-label") !== "暂停");
    check(stopwatch() && stopwatch()?.getAttribute("aria-label") !== "暂停", "在岛上暂停秒表，桌面秒表卡片也停住");
  } finally {
    await cancelAll();
    await saveWidgets(initial.widgets);
    await until(() => !stage.querySelector("[data-widget='timer'], [data-widget='stopwatch']"));
    stopService();
    localStorage.removeItem(TIMERS_KEY);
  }
}
