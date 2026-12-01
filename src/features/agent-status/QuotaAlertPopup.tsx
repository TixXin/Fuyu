import { useTranslation } from "../../i18n";
import { QUOTA_ALERT_ICONS } from "./quotaAlertIcons";
import { quotaAlertText, type QuotaAlert } from "./quotaAlerts";
import "./QuotaAlertPopup.css";

export function QuotaAlertPopup({ alert }: { alert: QuotaAlert }) {
  const { label } = quotaAlertText(alert, useTranslation().agent.quota);
  const Icon = QUOTA_ALERT_ICONS[alert.kind];

  return (
    <span className={`agent-quota-alert agent-quota-alert--${alert.kind}`} role="status">
      <Icon className="agent-quota-alert__icon" size={16} strokeWidth={2.2} aria-hidden="true" />
      <span className="agent-quota-alert__text">{label}</span>
    </span>
  );
}
