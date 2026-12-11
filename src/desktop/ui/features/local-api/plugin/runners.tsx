import { useTranslation } from "../../../i18n";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useLocalApiActivities } from "../activities/useLocalApiActivities";
import { activityContributions } from "./activityContributions.ts";
import { activitiesIsland } from "./islandState";
import { ACTIVITIES_OWNER } from "./owner.ts";

const runnerSlot = defineSlot<object>("island.runner/v1");

function ActivitiesRunner() {
  const t = useTranslation();
  const state = useLocalApiActivities();
  activitiesIsland.useProvide(state);
  useIslandContributions(ACTIVITIES_OWNER, "local-api.activities", activityContributions(state.activities, t));
  return null;
}

runnerSlot.add({ id: "local-api.activities", component: ActivitiesRunner }, ACTIVITIES_OWNER);
