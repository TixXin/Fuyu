import { useCallback } from "react";
import { defineSlot } from "../../plugin-kernel/slots";
import { useShellOpen } from "../shell-open/useShellOpen";
import { OWNER } from "./owner";
import { useUpdateContributions } from "./updateIsland";

type RunnerProps = {
  openSettings: (section: "updates") => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function UpdaterRunner({ openSettings }: RunnerProps) {
  const openUpdates = useCallback(() => openSettings("updates"), [openSettings]);
  useUpdateContributions(openUpdates);
  useShellOpen();
  return null;
}

runnerSlot.add({ id: "updater.runner", component: UpdaterRunner }, OWNER);
