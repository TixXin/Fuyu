import { createRunnerStore } from "../runnerStore";
import type { LocalApiActivities } from "../activities/useLocalApiActivities";

export const ACTIVITIES_OWNER = "messages";
export const activitiesIsland = createRunnerStore<LocalApiActivities | null>(null);
