import { useEffect } from "react";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { connectPomodoro, useFinishedPomodoro } from "../pomodoro.ts";
import { POMODORO_NOTICE } from "./notice.ts";
import { OWNER } from "./owner.ts";

const runnerSlot = defineSlot<object>("island.runner/v1");
const NONE: readonly IslandContribution[] = [];
const NOTICE: readonly IslandContribution[] = [{ kind: "notice", item: POMODORO_NOTICE }];

function PomodoroRunner() {
  const finished = useFinishedPomodoro();
  useEffect(connectPomodoro, []);
  useIslandContributions(OWNER, "daily-widgets.pomodoro", finished ? NOTICE : NONE);
  return null;
}

runnerSlot.add({ id: "daily-widgets.pomodoro", component: PomodoroRunner }, OWNER);
