import type { Context, DesktopWidgetSlotProps } from "@fuyu/plugin-base";
import { useEffect, useState, useSyncExternalStore } from "react";
import { diffText, formatTime, joinTime, localTimeZone, msUntilNextTick, systemUses12Hour, uses12Hour, zoneInfo } from "./clock.ts";
import { GlobeIcon, MoonIcon, SunIcon } from "./icons.tsx";
import { currentLocale, onLocaleChange } from "./locale.ts";
import { lang, text } from "./text.ts";
import { useWorldClock } from "./useWorldClock.ts";
import { widgetRows } from "./widgetRows.ts";

const SYSTEM_12 = systemUses12Hour();
const WIDGET_LABEL = { "zh-CN": "世界时钟", en: "World clock" };
const WIDGET_DESCRIPTION = { "zh-CN": "把关注的几个城市的时间摆在桌面上", en: "Keeps the time in your cities on the desktop" };

function useVisibleNow(visible: boolean, seconds: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!visible) return;
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      const at = Date.now();
      setNow(at);
      // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
      timer = setTimeout(tick, msUntilNextTick(at, seconds));
    };
    tick();
    return () => clearTimeout(timer);
  }, [visible, seconds]);
  return now;
}

export function addDesktopWidget(ctx: Context) {
  function WorldClockWidget({ height, visible, chrome }: DesktopWidgetSlotProps) {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state } = useWorldClock(ctx);
    const { settings } = state;
    const now = useVisibleNow(visible, settings.showSeconds);
    const rows = widgetRows(state.cities, { show: settings.showLocal, label: text.local, timeZone: localTimeZone() }, text.isZh, height);
    const twelve = uses12Hour(settings.timeFormat, SYSTEM_12);
    return (
      <div className={`fuyu-world-clock-widget fuyu-world-clock-widget--${chrome}`}>
        {rows.length === 0 ? (
          <p className="fuyu-world-clock__note">{text.empty}</p>
        ) : (
          rows.map((row) => {
            const info = zoneInfo(now, row.timeZone);
            const diff = row.local ? "" : diffText(info.offsetHours, settings.diffMode, text);
            return (
              <div key={row.key} className="fuyu-world-clock-widget__row">
                <span className="fuyu-world-clock-widget__icon" title={info.isDaytime ? text.day : text.night}>
                  {info.isDaytime ? <SunIcon /> : <MoonIcon />}
                </span>
                <span className="fuyu-world-clock-widget__city">
                  <span className="fuyu-world-clock-widget__name">{row.label}</span>
                  {diff && <span className="fuyu-world-clock-widget__sub">{diff}</span>}
                </span>
                <span className="fuyu-world-clock-widget__time">{joinTime(formatTime(info.parts, twelve, settings.showSeconds, lang), lang)}</span>
              </div>
            );
          })
        )}
      </div>
    );
  }

  ctx.slots.add("desktop.widget/v1", {
    id: "world-clock-desktop",
    label: WIDGET_LABEL,
    description: WIDGET_DESCRIPTION,
    icon: GlobeIcon,
    sizes: ["s", "m", "l", "w"],
    defaultSize: "m",
    resizable: { minWidth: 176, minHeight: 64, maxWidth: 560, maxHeight: 320, step: 16 },
    defaultChrome: "glass",
    component: WorldClockWidget,
  });
}
