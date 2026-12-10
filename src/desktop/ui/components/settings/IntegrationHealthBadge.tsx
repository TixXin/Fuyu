import { useTranslation } from "../../i18n";
import { formatHealthTime, healthTone, type IntegrationHealth } from "../../lib/integration-health/health";
import "./IntegrationHealthBadge.css";

export function IntegrationHealthBadge({
  health,
  showOk = false,
}: {
  health?: IntegrationHealth | null;
  showOk?: boolean;
}) {
  const text = useTranslation().settings.integrationHealth;
  if (!health) return null;
  if (health.status === "ok" && !showOk) return null;

  const tone = healthTone(health.status);
  const label = text.status[health.status];
  const title = typeof health.lastSuccessAt === "number"
    ? text.lastSuccess(formatHealthTime(health.lastSuccessAt, Date.now()))
    : text.neverSynced;

  return (
    <span
      className="integration-health-badge"
      data-status={health.status}
      data-tone={tone}
      title={title}
      role="status"
    >
      <span className="integration-health-badge__dot" aria-hidden="true" />
      {label}
    </span>
  );
}
