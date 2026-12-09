import { BellRing, ExternalLink } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { openResetFeedUrl, type ResetFeedSnapshot } from "./api";
import { activeBannerEvents, officialResetActionUrl, officialResetText } from "./model";
import { useOfficialResetSettings } from "./useOfficialResetSettings";
import "./OfficialResetStrip.css";

export function OfficialResetStrip({
  snapshot,
  hiddenProviders,
  now,
}: {
  snapshot: ResetFeedSnapshot | null;
  hiddenProviders: readonly string[];
  now: number;
}) {
  const [settings] = useOfficialResetSettings();
  const text = useTranslation().agent.officialReset;
  const items = activeBannerEvents(snapshot, settings, hiddenProviders, now);
  if (items.length === 0) return null;

  return (
    <div className="agent-reset-strip" role="region" aria-label={text.stripLabel}>
      {items.map((event) => {
        const formatted = officialResetText(event, text, now);
        const url = officialResetActionUrl(event);
        const tone = event.kind === "bankedResetExpiring" || event.kind === "globalResetScheduled" ? "warn" : "fresh";
        const tooltip = [formatted.label, event.summary, event.sourceAuthor ? `@${event.sourceAuthor}` : null].filter(Boolean).join("\n");
        if (url) {
          return (
            <button
              key={event.id}
              type="button"
              className={`agent-reset-strip__item agent-reset-strip__item--${tone}`}
              title={tooltip}
              onClick={() => openResetFeedUrl(url)}
            >
              <BellRing className="agent-reset-strip__icon" size={12} strokeWidth={2.2} aria-hidden="true" />
              <span className="agent-reset-strip__text">{formatted.label}</span>
              <ExternalLink className="agent-reset-strip__ext" size={11} strokeWidth={2} aria-hidden="true" />
            </button>
          );
        }
        return (
          <div key={event.id} className={`agent-reset-strip__item agent-reset-strip__item--${tone}`} title={tooltip}>
            <BellRing className="agent-reset-strip__icon" size={12} strokeWidth={2.2} aria-hidden="true" />
            <span className="agent-reset-strip__text">{formatted.label}</span>
          </div>
        );
      })}
    </div>
  );
}
