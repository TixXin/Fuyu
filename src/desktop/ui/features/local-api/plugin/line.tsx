import { defineSlot } from "../../plugin-kernel/slots";
import { ActivityLine } from "../activities/ActivityLine";
import { lineActivity } from "../activities/activityModel.ts";
import { ACTIVITY_LINE } from "./activityContributions.ts";
import { activitiesIsland } from "./islandState";
import { ACTIVITIES_OWNER } from "./owner.ts";

const lineSlot = defineSlot<object>("island.line/v1");

function ActivityLineItem() {
  const state = activitiesIsland.use();
  const activity = state && lineActivity(state.activities);
  return activity ? <ActivityLine activity={activity} others={state.activities.length - 1} /> : null;
}

lineSlot.add({ id: ACTIVITY_LINE, component: ActivityLineItem }, ACTIVITIES_OWNER);
