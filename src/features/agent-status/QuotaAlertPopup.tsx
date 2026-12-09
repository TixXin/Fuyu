import { useTranslation } from "../../i18n";
import { QUOTA_ALERT_ICONS } from "./quotaAlertIcons";
import { quotaAlertText, type QuotaAlert } from "./quotaAlerts";
import { openResetFeedUrl } from "./reset-feed/api";
import { officialResetActionUrl } from "./reset-feed/model";
import "./QuotaAlertPopup.css";

export function QuotaAlertPopup({ alert }: { alert: QuotaAlert }) {
  const t = useTranslation();
  const { label } = quotaAlertText(alert, t.agent.quota, t.agent.officialReset);
  const Icon = QUOTA_ALERT_ICONS[alert.kind];
  const actionUrl = alert.kind === "officialReset" ? officialResetActionUrl(alert.event) : null;

  if (actionUrl) {
    return (
      <button
        type="button"
        className={`agent-quota-alert agent-quota-alert--${alert.kind} agent-quota-alert--link`}
        onClick={(event) => {
          event.stopPropagation();
          openResetFeedUrl(actionUrl);
        }}
        title={label}
      >
        <Icon className="agent-quota-alert__icon" size={16} strokeWidth={2.2} aria-hidden="true" />
        <span className="agent-quota-alert__text">{label}</span>
      </button>
    );
  }

  return (
    <span className={`agent-quota-alert agent-quota-alert--${alert.kind}`} role="status">
      <Icon className="agent-quota-alert__icon" size={16} strokeWidth={2.2} aria-hidden="true" />
      <span className="agent-quota-alert__text">{label}</span>
    </span>
  );
}
