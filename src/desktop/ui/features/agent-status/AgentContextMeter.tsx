import { useTranslation } from "../../i18n";
import { formatTokens } from "./sessionList";
import "./AgentContextMeter.css";

export function AgentContextMeter({ tokens, percent, className }: { tokens?: number | null; percent?: number | null; className: string }) {
  const text = useTranslation().agent.sessions;
  if (!tokens) return null;
  const size = formatTokens(tokens);
  if (percent === null || percent === undefined) return <span className={className}>{text.contextTokens(size)}</span>;
  const used = Math.min(100, Math.max(0, Math.round(percent)));
  const level = used >= 90 ? "high" : used >= 70 ? "mid" : "low";
  const label = text.contextUsed(used, size);
  return (
    <span className={`${className} agent-context agent-context--${level}`} title={label} role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={used}>
      <span className="agent-context__label" aria-hidden="true">{text.contextShort}</span>
      <span className="agent-context__track" aria-hidden="true">
        <i className="agent-context__fill" style={{ width: `${used}%` }} />
      </span>
      <span className="agent-context__value">{used}%</span>
    </span>
  );
}
