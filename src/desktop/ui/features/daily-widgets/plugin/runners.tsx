import { useEffect } from "react";
import { BUILTIN } from "@fuyu/plugin-base/client/slots";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { connectPomodoro, useFinishedPomodoro } from "../pomodoro.ts";
import { POMODORO_NOTICE } from "./notice.ts";

const runnerSlot = defineSlot<object>("island.runner/v1");
const NONE: readonly IslandContribution[] = [];
const NOTICE: readonly IslandContribution[] = [{ kind: "notice", item: POMODORO_NOTICE }];

function PomodoroRunner() {
  const finished = useFinishedPomodoro();
  useEffect(connectPomodoro, []);
  useIslandContributions(BUILTIN, "daily-widgets.pomodoro", finished ? NOTICE : NONE);
  return null;
}

runnerSlot.add({ id: "daily-widgets.pomodoro", component: PomodoroRunner });
