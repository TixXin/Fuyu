import { ChevronLeft, Clock } from "lucide-react";
import { IslandHoverCard } from "../../components/IslandHoverCard";
import { MiniRing } from "../../components/MiniRing";
import { useTranslation } from "../../i18n";
import { useIslandBack } from "../../lib/island-back/useIslandBack";
import { AgentProviderIcon } from "./AgentProviderIcon";
import { AgentTokenHistory } from "./AgentTokenHistory";
import { WorkbuddyRefreshButton } from "./credits/WorkbuddyRefresh";
import { creditParts, InlineCreditsLink, usagePercentLabel, useLineHover } from "./UsageBits";
import { DEFAULT_USAGE_VIEW, USAGE_SOURCE_ICONS, USAGE_SOURCE_LABELS, type AgentUsages, type UsageView } from "./usage";
import { buildOverviewCards, type OverviewCard, type QuotaTone } from "./usageOverview";
import { useAgentTokenHistory } from "./useAgentTokenHistory";
import { useAgentUsages } from "./useAgentUsages";
import "./AgentUsageOverview.css";

const TONE_COLOR: Record<QuotaTone, string> = {
  ok: "var(--overview-ok)",
  warn: "var(--overview-warn)",
  danger: "var(--overview-danger)",
};

export function AgentUsageOverview({
  usages: given,
  view = DEFAULT_USAGE_VIEW,
  onBack,
}: {
  usages?: AgentUsages;
  view?: UsageView;
  onBack?: () => void;
}) {
  const t = useTranslation();
  const text = t.agent.usage;
  const own = useAgentUsages(given === undefined);
  const usages = given ?? own;
  const tokenHistory = useAgentTokenHistory(true);
  const show = view.show ?? "used";
  const hover = useLineHover(show);
  const hasTokenSection = Boolean(tokenHistory && (tokenHistory.days.length > 0 || tokenHistory.scanning));

  useIslandBack(Boolean(onBack), () => {
    onBack?.();
  });

  const cards = buildOverviewCards(usages, view, {
    fiveHour: text.fiveHour,
    weekly: text.weeklyShort,
    monthly: text.monthlyShort,
    gemini: text.modelGroupGemini,
    thirdParty: text.modelGroupThirdParty,
    names: text.windowNames,
  });

  const renderCardBody = (card: OverviewCard) => {
    const providerName = USAGE_SOURCE_LABELS[card.source];

    if (card.kind === "single") {
      return (
        <div className="usage-overview__metric">
          <MiniRing
            className="usage-overview__ring usage-overview__ring--single"
            rings={[{ value: card.ring.ratio, color: TONE_COLOR[card.ring.tone] }]}
            size={78}
            strokeWidth={6}
            trackColor="var(--overview-track)"
            label={`${card.ring.display}%`}
            ariaLabel={`${text.of(providerName)} ${card.ring.label} ${usagePercentLabel(card.ring.used, show, text)}`}
          />
          <span className="usage-overview__caption">{card.ring.label}</span>
        </div>
      );
    }

    if (card.kind === "concentric") {
      const aria = `${text.of(providerName)} ${card.inner.label} ${usagePercentLabel(card.inner.used, show, text)}, ${card.outer.label} ${usagePercentLabel(card.outer.used, show, text)}`;
      return (
        <div className="usage-overview__metric">
          <MiniRing
            className="usage-overview__ring usage-overview__ring--concentric"
            rings={[
              { value: card.outer.ratio, color: TONE_COLOR[card.outer.tone] },
              { value: card.inner.ratio, color: TONE_COLOR[card.inner.tone] },
            ]}
            size={78}
            strokeWidth={5.5}
            gap={3.5}
            trackColor="var(--overview-track)"
            label={`${card.center.display}%`}
            ariaLabel={aria}
          />
          <div className="usage-overview__legend">
            <span className="usage-overview__legend-item">
              <i className="usage-overview__dot usage-overview__dot--inner" style={{ borderColor: TONE_COLOR[card.inner.tone] }} aria-hidden="true" />
              <span>{card.inner.label}</span>
            </span>
            <span className="usage-overview__legend-sep" aria-hidden="true">·</span>
            <span className="usage-overview__legend-item">
              <i className="usage-overview__dot" style={{ background: TONE_COLOR[card.outer.tone] }} aria-hidden="true" />
              <span>{card.outer.label}</span>
            </span>
          </div>
        </div>
      );
    }

    if (card.kind === "dual") {
      return (
        <div className="usage-overview__dual">
          {card.rings.map((ring) => (
            <div key={ring.key} className="usage-overview__dual-item">
              <MiniRing
                className="usage-overview__ring usage-overview__ring--dual"
                rings={[{ value: ring.ratio, color: TONE_COLOR[ring.tone] }]}
                size={56}
                strokeWidth={4.5}
                trackColor="var(--overview-track)"
                label={`${ring.display}%`}
                ariaLabel={`${text.of(providerName)} ${ring.label} ${usagePercentLabel(ring.used, show, text)}`}
              />
              <span className="usage-overview__caption">{ring.label}</span>
            </div>
          ))}
        </div>
      );
    }

    if (card.kind === "balance") {
      return (
        <div className="usage-overview__metric usage-overview__metric--balance">
          <div className="usage-overview__balance">
            <strong className="usage-overview__amount">{card.total}</strong>
            <span className="usage-overview__currency">{card.currency}</span>
          </div>
          <span className="usage-overview__caption">{text.accountBalance}</span>
        </div>
      );
    }

    if (!card.line.credit) return null;
    const parts = creditParts(card.line.credit, text, show);
    return (
      <div className="usage-overview__metric usage-overview__metric--balance">
        <div className="usage-overview__balance">
          <strong className="usage-overview__amount">{parts.value}</strong>
          <span className="usage-overview__currency">{parts.unit}</span>
        </div>
        <span className="usage-overview__foot">
          <span className="usage-overview__caption">{parts.detail}</span>
          <InlineCreditsLink credit={card.line.credit} show={show} />
        </span>
      </div>
    );
  };

  return (
    <section className="agent-usage-overview" aria-label={text.overview}>
      <header className="usage-overview__bar">
        {onBack && (
          <button type="button" className="usage-overview__back" data-window-drag="false" onClick={onBack}>
            <ChevronLeft size={13} strokeWidth={2.2} aria-hidden="true" />
            <span>{text.overviewBack}</span>
          </button>
        )}
        <h2 className="usage-overview__title">{text.overview}</h2>
        <span className="usage-overview__count">{text.overviewSources(cards.length)}</span>
      </header>
      <div className="usage-overview__body">
        {cards.length === 0 && !hasTokenSection ? (
          <div className="usage-overview__empty">{text.overviewEmpty}</div>
        ) : (
          <>
            {cards.length > 0 && (
              <div className="usage-overview__grid">
                {cards.map((card) => {
                  const name = USAGE_SOURCE_LABELS[card.source];
                  const stale = "stale" in card && card.stale;
                  return (
                    <IslandHoverCard
                      key={card.source}
                      lines={hover(card.line, usages.readAt)}
                      alignTo=":scope"
                      anchorClassName="usage-overview__hover"
                    >
                      <article
                        className={`usage-overview__card${stale ? " usage-overview__card--stale" : ""}`}
                        data-source={card.source}
                        data-card-kind={card.kind}
                      >
                        <header className="usage-overview__card-head">
                          <span className="usage-overview__provider">
                            <AgentProviderIcon provider={USAGE_SOURCE_ICONS[card.source]} size={14} />
                            <span className="usage-overview__name">{name}</span>
                          </span>
                          {card.source === "workbuddy" && <WorkbuddyRefreshButton variant="icon" />}
                          {stale && (
                            <span className="usage-overview__stale" role="img" aria-label={text.stale} title={text.stale}>
                              <Clock size={12} strokeWidth={2} aria-hidden="true" />
                            </span>
                          )}
                        </header>
                        {renderCardBody(card)}
                      </article>
                    </IslandHoverCard>
                  );
                })}
              </div>
            )}
            <AgentTokenHistory history={tokenHistory} nowMs={usages.readAt} />
          </>
        )}
      </div>
    </section>
  );
}
