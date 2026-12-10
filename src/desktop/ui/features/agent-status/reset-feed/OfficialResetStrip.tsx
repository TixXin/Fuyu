import { BellRing, ExternalLink } from "lucide-react";
import { useTranslation } from "../../../i18n";
import type { AgentUsages } from "../usage";
import { openResetFeedUrl, type ResetFeedSnapshot } from "./api";
import { creditAdviceBanners } from "./creditAdvisor";
import { activeBannerEvents, formatRemainingSpan, officialResetActionUrl, officialResetText, RESET_PROVIDER_LABELS } from "./model";
import { useOfficialResetSettings } from "./useOfficialResetSettings";
import "./OfficialResetStrip.css";

type StripItem = {
  id: string;
  label: string;
  tooltip: string;
  tone: "warn" | "fresh";
  url: string | null;
};

export function OfficialResetStrip({
  snapshot,
  usages,
  hiddenProviders,
  now,
}: {
  snapshot: ResetFeedSnapshot | null;
  usages?: AgentUsages;
  hiddenProviders: readonly string[];
  now: number;
}) {
  const [settings] = useOfficialResetSettings();
  const text = useTranslation().agent.officialReset;
  const adviceItems: StripItem[] = creditAdviceBanners(usages, snapshot, hiddenProviders, now).map((banner) => {
    const name = RESET_PROVIDER_LABELS[banner.provider];
    if (banner.kind === "holdCard") {
      const span = banner.effectiveAt && banner.effectiveAt > now ? formatRemainingSpan(banner.effectiveAt - now, text) : null;
      const label = span ? text.holdCardIn(name, span, banner.remaining) : text.holdCard(name, banner.remaining);
      return { id: banner.id, label, tooltip: label, tone: banner.tone, url: banner.url };
    }
    const span = banner.expiresAt && banner.expiresAt > now ? formatRemainingSpan(banner.expiresAt - now, text) : text.soon;
    const label = text.personalExpiring(name, banner.remaining, span);
    return { id: banner.id, label, tooltip: label, tone: banner.tone, url: banner.url };
  });
  const officialItems: StripItem[] = activeBannerEvents(snapshot, settings, hiddenProviders, now).map((event) => {
    const formatted = officialResetText(event, text, now);
    const tone = event.kind === "bankedResetExpiring" || event.kind === "globalResetScheduled" ? "warn" : "fresh";
    const tooltip = [formatted.label, event.summary, event.sourceAuthor ? `@${event.sourceAuthor}` : null].filter(Boolean).join("\n");
    return { id: event.id, label: formatted.label, tooltip, tone, url: officialResetActionUrl(event) };
  });
  const items = [...adviceItems, ...officialItems].slice(0, 3);
  if (items.length === 0) return null;

  return (
    <div className="agent-reset-strip" role="region" aria-label={text.stripLabel}>
      {items.map((item) => {
        if (item.url) {
          const href = item.url;
          return (
            <button
              key={item.id}
              type="button"
              className={`agent-reset-strip__item agent-reset-strip__item--${item.tone}`}
              title={item.tooltip}
              onClick={() => openResetFeedUrl(href)}
            >
              <BellRing className="agent-reset-strip__icon" size={12} strokeWidth={2.2} aria-hidden="true" />
              <span className="agent-reset-strip__text">{item.label}</span>
              <ExternalLink className="agent-reset-strip__ext" size={11} strokeWidth={2} aria-hidden="true" />
            </button>
          );
        }
        return (
          <div key={item.id} className={`agent-reset-strip__item agent-reset-strip__item--${item.tone}`} title={item.tooltip}>
            <BellRing className="agent-reset-strip__icon" size={12} strokeWidth={2.2} aria-hidden="true" />
            <span className="agent-reset-strip__text">{item.label}</span>
          </div>
        );
      })}
    </div>
  );
}
