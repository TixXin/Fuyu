import { defineSlot, type IslandNoticeMeta } from "../../plugin-kernel/slots";
import { ActivityNotice, ActivityNoticeActions } from "../activities/ActivityNotice";
import { noticeActivity } from "../activities/activityModel.ts";
import { ACTIVITY_NOTICE } from "./activityContributions.ts";
import { activitiesIsland } from "./islandState";
import { ACTIVITIES_OWNER } from "./owner.ts";

const noticeSlot = defineSlot<object, IslandNoticeMeta<object>>("island.notice/v1");

function NoticeContent() {
  const state = activitiesIsland.use();
  const activity = state && noticeActivity(state.activities);
  return activity ? <ActivityNotice key={activity.id} activity={activity} /> : null;
}

function NoticeActions() {
  const state = activitiesIsland.use();
  const activity = state && noticeActivity(state.activities);
  return activity && state ? <ActivityNoticeActions activity={activity} state={state} /> : null;
}

noticeSlot.add({ id: ACTIVITY_NOTICE, order: 40, component: NoticeContent, actions: NoticeActions }, ACTIVITIES_OWNER);
