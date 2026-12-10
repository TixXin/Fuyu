import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { SettingsTarget } from "../island/ActionResultCard";
import type { ActionsIsland } from "../island/useActionRuns.ts";

export type ActionsIslandStore = ActionsIsland & { openSettings: (target: SettingsTarget) => void };

export const actionsIsland = createRunnerStore<ActionsIslandStore | null>(null);
