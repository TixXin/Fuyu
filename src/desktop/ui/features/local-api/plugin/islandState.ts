import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { LocalApiActivities } from "../activities/useLocalApiActivities";

export const activitiesIsland = createRunnerStore<LocalApiActivities | null>(null);
