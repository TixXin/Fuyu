import { useTranslation } from "../../../i18n";
import { pressKey, percentText, type LocalApiActivity } from "./activityModel.ts";
import { ActivityIcon } from "./ActivityIcon";
import type { LocalApiActivities } from "./useLocalApiActivities";
import "../../../components/notice/IslandNotice.css";
import "./Activities.css";

export function ActivityNotice({ activity }: { activity: LocalApiActivity }) {
  const t = useTranslation().activities;
  const percent = percentText(activity.progress);
  const state = t.states[activity.state];
  return (
    <span className="screenshot-notice local-api-activity" role="status" title={activity.body ?? undefined} aria-label={t.label(activity.name, activity.title, percent ?? state)}>
      <ActivityIcon activity={activity} />
      <span className="screenshot-notice__text">
        <span className="local-api-activity__name">{activity.name}</span>
        {activity.title}
      </span>
      {percent !== null && <span className="local-api-activity__percent">{percent}</span>}
    </span>
  );
}

export function ActivityNoticeActions({ activity, state }: { activity: LocalApiActivity; state: LocalApiActivities }) {
  const t = useTranslation().activities;
  const key = pressKey(activity);
  if (state.failed.has(key)) return <span className="local-api-activity__sent" role="alert">{t.pressFailed}</span>;
  if (state.pressed.has(key)) return <span className="local-api-activity__sent">{t.sent}</span>;
  return (
    <span className="screenshot-notice__actions">
      {activity.buttons.map((button) => (
        <button
          key={button.id}
          className="screenshot-notice__action local-api-activity__button"
          type="button"
          onClick={(event) => {
            event.stopPropagation();
            state.press(activity, button.id);
          }}
        >
          {button.label}
        </button>
      ))}
    </span>
  );
}
