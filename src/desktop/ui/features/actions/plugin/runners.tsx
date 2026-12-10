import { useEffect, useMemo, useState } from "react";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useTranslation } from "../../../i18n";
import { noticeLine } from "../island/ActionNotice";
import type { SettingsTarget } from "../island/ActionResultCard";
import { useActionRuns } from "../island/useActionRuns.ts";
import { useActionsMirror } from "../useActionsMirror";
import { actionsIsland } from "./islandState";
import { OWNER } from "./owner.ts";
import { ACTIONS_PAGE } from "./page.ts";

type RunnerProps = {
  openIslandPage: (page: string) => void;
  openSettings: (section: SettingsTarget) => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const SLOW_MS = 600;

function ActionsMirrorRunner() {
  useActionsMirror();
  return null;
}

function useSlow(key: string | null) {
  const [slow, setSlow] = useState<string | null>(null);
  useEffect(() => {
    if (key === null) return;
    const timer = window.setTimeout(() => setSlow(key), SLOW_MS);
    return () => window.clearTimeout(timer);
  }, [key]);
  return key !== null && slow === key;
}

function ActionsIslandRunner({ openIslandPage, openSettings }: RunnerProps) {
  const runs = useActionRuns(useMemo(() => () => openIslandPage(ACTIONS_PAGE), [openIslandPage]));
  const slow = useSlow(runs.running?.runId ?? null);
  const measure = noticeLine(runs.running, runs.card, useTranslation().actions) ?? undefined;
  actionsIsland.useProvide(useMemo(() => ({ ...runs, openSettings }), [openSettings, runs]));
  const list: IslandContribution[] = [];
  if (runs.card || slow) list.push({ kind: "notice", item: "actions.run", measure });
  if (runs.card) list.push({ kind: "reveal", reveal: "always" });
  if (runs.running) list.push({ kind: "busy" });
  useIslandContributions(OWNER, "actions.island", list);
  return null;
}

runnerSlot.add({ id: "actions.mirror", component: ActionsMirrorRunner }, OWNER);
runnerSlot.add({ id: "actions.island", component: ActionsIslandRunner }, OWNER);
