import { Cloud, HardDrive } from "lucide-react";
import { useTranslation } from "../../i18n";
import "./AiSourceBadge.css";

export function AiSourceBadge({ local }: { local: boolean }) {
  const t = useTranslation().ai;
  const Icon = local ? HardDrive : Cloud;
  return (
    <span className={`ai-source-badge${local ? " ai-source-badge--local" : ""}`} title={local ? t.localHint : t.cloudHint} data-source={local ? "local" : "cloud"}>
      <Icon size={11} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
      <span>{local ? t.local : t.cloud}</span>
    </span>
  );
}
