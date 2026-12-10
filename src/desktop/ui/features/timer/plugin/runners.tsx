import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "../../../i18n";
import { visibilityInterval } from "../../../lib/useVisibilityInterval";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useTimers } from "../store";
import { hasChip } from "../TimerChip";
import { clockText, shownMs, shownTimer } from "../timers";
import { useBreakReminders } from "../useBreakReminders";
import { useIslandReminder } from "../useIslandReminder";
import { useIslandTimer } from "../useIslandTimer";
import { useTimerEngine } from "../useTimerEngine";
import { TIMER_CHIP_HINT, timerIsland } from "./islandState";
import { OWNER } from "./owner.ts";

type IslandRunnerProps = {
  features: { timer?: boolean };
  openEnabledPage: (page: "timer") => void;
};

const runnerSlot = defineSlot<object>("island.runner/v1");

function TimerEngine() {
  useTimerEngine();
  return null;
}

function BreakReminders() {
  useBreakReminders();
  return null;
}

function TimerIsland({ features, openEnabledPage }: IslandRunnerProps) {
  const t = useTranslation();
  const { ringing } = useIslandTimer(features.timer === true, openEnabledPage);
  const reminder = useIslandReminder();
  const { timers } = useTimers();
  const chip = hasChip(timers);
  const hasRunning = timers.some((timer) => timer.runningSince !== null);
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    setNow(Date.now());
    if (!hasRunning) return;
    return visibilityInterval(() => setNow(Date.now()), 1000);
  }, [hasRunning, timers]);
  timerIsland.useProvide(useMemo(() => ({ ringing, reminder }), [ringing, reminder]));
  const list: IslandContribution[] = [];
  if (ringing.length > 0) list.push({ kind: "notice", item: "timer" });
  if (reminder) list.push({ kind: "notice", item: "reminder" });
  if (chip) list.push({ kind: "hint", key: TIMER_CHIP_HINT });
  const activeTimer = features.timer === true ? shownTimer(timers, now) : null;
  if (activeTimer) {
    const timeText = clockText(shownMs(activeTimer, now), activeTimer.kind === "countdown");
    list.push({
      kind: "hoverCard",
      id: `timer:${activeTimer.id}`,
      category: "timer",
      priority: activeTimer.alerted ? 95 : 52,
      urgent: activeTimer.alerted,
      page: "timer",
      title: timeText,
      subtitle: activeTimer.runningSince !== null
        ? t.island.hoverPreviewCard.timerRunning
        : t.island.hoverPreviewCard.timerPaused,
      chips: "timer",
    });
  }
  useIslandContributions(OWNER, "timer.island", list);
  return null;
}

const islandRunnerSlot = defineSlot<IslandRunnerProps>("island.runner/v1");

runnerSlot.add({ id: "timer.engine", component: TimerEngine }, OWNER);
runnerSlot.add({ id: "timer.break-reminders", component: BreakReminders }, OWNER);
islandRunnerSlot.add({ id: "timer.island", component: TimerIsland }, OWNER);
