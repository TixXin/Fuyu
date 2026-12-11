import { useEffect, useState } from "react";
import { useLocale } from "../../i18n";
import { usePageHidden } from "../../lib/usePageHidden";
import { formatClockChip, msUntilNextTick } from "./clockPrefs";
import { useClockPrefs } from "./useClockPrefs";
import "./ClockChip.css";

export const CLOCK_CHIP_WIDTH = 54;

export function ClockChip({ onOpenPage }: { onOpenPage?: (page: "calendar") => void }) {
  const { locale } = useLocale();
  const [prefs] = useClockPrefs();
  const hidden = usePageHidden();
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    if (hidden) return;
    let timer: number | undefined;
    const tick = () => {
      const current = Date.now();
      setNow(current);
      timer = window.setTimeout(tick, msUntilNextTick(current, prefs.showSeconds));
    };
    tick();
    return () => {
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [hidden, prefs.showSeconds]);

  const { date, time, full, parts } = formatClockChip(new Date(now), prefs, locale);
  const period = parts.period && <span className={`clock-chip__period clock-chip__period--${prefs.periodSize}`}>{parts.period}</span>;
  const content = (
    <>
      {date && <span className="clock-chip__date">{date}</span>}
      {period ? (
        <span className="clock-chip__time">
          {parts.periodFirst && period}
          {parts.digits}
          {!parts.periodFirst && period}
        </span>
      ) : (
        <span className="clock-chip__time">{time}</span>
      )}
    </>
  );

  if (prefs.clickAction === "calendar" && onOpenPage) {
    return (
      <button
        type="button"
        className="clock-chip clock-chip--button"
        aria-label={full}
        title={full}
        onClick={(event) => {
          event.stopPropagation();
          onOpenPage("calendar");
        }}
      >
        {content}
      </button>
    );
  }

  return (
    <span className="clock-chip" aria-label={full} title={full}>
      {content}
    </span>
  );
}
