import { useTranslation } from "../../../i18n";
import { percentText, type LocalApiActivity } from "./activityModel.ts";
import { ActivityIcon } from "./ActivityIcon";
import "./Activities.css";

export function ActivityLine({ activity, others }: { activity: LocalApiActivity; others: number }) {
  const t = useTranslation().activities;
  const percent = percentText(activity.progress);
  return (
    <span className="island__active-task local-api-activity-line" key={activity.id}>
      <ActivityIcon activity={activity} size={12} />
      <span className="local-api-activity-line__title">{activity.title}</span>
      <span className="local-api-activity__percent">{percent ?? t.states[activity.state]}</span>
      {others > 0 && <span className="local-api-activity-line__more">{t.more(others)}</span>}
      {activity.progress !== null && (
        <span className="local-api-activity-line__bar" aria-hidden="true">
          <span style={{ transform: `scaleX(${activity.progress})` }} />
        </span>
      )}
    </span>
  );
}
