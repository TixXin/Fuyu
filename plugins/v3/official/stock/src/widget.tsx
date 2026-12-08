import { useId, type KeyboardEvent } from "react";
import { AreaSpark, MiniSpark } from "./chart.tsx";
import { ArrowIcon, StockIcon } from "./icons.tsx";
import {
  displayCode,
  formatChange,
  formatPercent,
  formatPrice,
  marketBadge,
  trendOf,
  type ColorScheme,
  type StockState,
} from "./model.ts";
import { text } from "./text.ts";
import { tallyQuotes, widgetPlan } from "./widgetLayout.ts";
import "./widget.css";

function activateOnKey(action: (() => void) | null) {
  return (event: KeyboardEvent) => {
    if (!action) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      action();
    }
  };
}

function schemeClass(scheme: ColorScheme): string {
  return scheme === "greenUp" ? " is-green-up" : "";
}

export function StockWidget({
  state,
  width,
  height,
  onOpenPage,
  onOpenSettings,
}: {
  state: StockState;
  width: number;
  height: number;
  onOpenPage: (() => void) | null;
  onOpenSettings: (() => void) | null;
}) {
  const gradId = useId();
  const { settings, quotes, trends, status } = state;
  const stocks = settings.stocks;
  const scheme = schemeClass(settings.colorScheme);

  if (stocks.length === 0) {
    const action = onOpenSettings ?? onOpenPage;
    return (
      <div
        className={`fuyu-stock-widget is-empty${action ? " is-clickable" : ""}${scheme}`}
        role={action ? "button" : undefined}
        tabIndex={action ? 0 : undefined}
        onClick={() => action?.()}
        onKeyDown={activateOnKey(action)}
      >
        <StockIcon size={18} />
        <span className="fuyu-stock-widget__empty-text">{text.setupHint}</span>
      </div>
    );
  }

  const plan = widgetPlan(width, height, stocks.length);
  const lead = stocks[0];
  const leadQuote = quotes[lead.id];
  const leadTrend = trendOf(leadQuote);
  const leadSeries = trends?.[lead.id];
  const rootClass = [
    "fuyu-stock-widget",
    `is-${plan.mode}`,
    onOpenPage ? "is-clickable" : "",
    settings.colorScheme === "greenUp" ? "is-green-up" : "",
  ]
    .filter(Boolean)
    .join(" ");

  if (plan.mode === "compact") {
    return (
      <div
        className={rootClass}
        role={onOpenPage ? "button" : undefined}
        tabIndex={onOpenPage ? 0 : undefined}
        onClick={() => onOpenPage?.()}
        onKeyDown={activateOnKey(onOpenPage)}
        title={`${lead.name} ${displayCode(lead)}`}
      >
        <div className="fuyu-stock-widget__compact-head">
          <span className="fuyu-stock-widget__name">{lead.name}</span>
          <span className="fuyu-stock-widget__code">{displayCode(lead)}</span>
        </div>
        <div className={`fuyu-stock-widget__compact-price is-${leadTrend}`}>
          {formatPrice(leadQuote?.price ?? null)}
        </div>
        <div className="fuyu-stock-widget__compact-foot">
          <span className={`fuyu-stock-widget__pill is-${leadTrend}`}>
            {(leadTrend === "up" || leadTrend === "down") && <ArrowIcon direction={leadTrend} size={10} />}
            <span>{leadQuote && leadQuote.price !== null ? formatPercent(leadQuote.percent) : "--"}</span>
          </span>
          {stocks.length > 1 && <span className="fuyu-stock-widget__count">{`+${stocks.length - 1}`}</span>}
        </div>
      </div>
    );
  }

  if (plan.mode === "wide") {
    const others = stocks.slice(1, 1 + plan.sideRows);
    return (
      <div
        className={rootClass}
        role={onOpenPage ? "button" : undefined}
        tabIndex={onOpenPage ? 0 : undefined}
        onClick={() => onOpenPage?.()}
        onKeyDown={activateOnKey(onOpenPage)}
      >
        <div className={`fuyu-stock-widget__lead is-${leadTrend}`}>
          <div className="fuyu-stock-widget__lead-head">
            <span className="fuyu-stock-widget__name">{lead.name}</span>
            <span className="fuyu-stock-widget__badge">{marketBadge(lead)}</span>
          </div>
          <div className="fuyu-stock-widget__lead-price">{formatPrice(leadQuote?.price ?? null)}</div>
          <div className="fuyu-stock-widget__lead-foot">
            <span className={`fuyu-stock-widget__pill is-${leadTrend}`}>
              {leadQuote && leadQuote.price !== null ? formatPercent(leadQuote.percent) : "--"}
            </span>
            {others.length === 0 && leadQuote && leadQuote.change !== null && (
              <span className="fuyu-stock-widget__delta">{formatChange(leadQuote.change, leadQuote.price)}</span>
            )}
          </div>
        </div>

        {others.length > 0 ? (
          <ul className="fuyu-stock-widget__side-list">
            {others.map((stock) => {
              const quote = quotes[stock.id];
              const trend = trendOf(quote);
              return (
                <li key={stock.id} className={`fuyu-stock-widget__side-row is-${trend}`}>
                  <span className="fuyu-stock-widget__bar" aria-hidden="true" />
                  <span className="fuyu-stock-widget__side-name">{stock.name}</span>
                  <span className="fuyu-stock-widget__side-pct">
                    {quote && quote.price !== null ? formatPercent(quote.percent) : "--"}
                  </span>
                </li>
              );
            })}
          </ul>
        ) : (
          <div className="fuyu-stock-widget__spark-wrap">
            <AreaSpark series={leadSeries} trend={leadTrend} gradId={gradId} height={54} />
          </div>
        )}
      </div>
    );
  }

  if (plan.mode === "strip") {
    const cards = stocks.slice(1, 1 + plan.stripCards);
    return (
      <div
        className={rootClass}
        role={onOpenPage ? "button" : undefined}
        tabIndex={onOpenPage ? 0 : undefined}
        onClick={() => onOpenPage?.()}
        onKeyDown={activateOnKey(onOpenPage)}
      >
        <div className={`fuyu-stock-widget__strip-lead is-${leadTrend}`}>
          <div className="fuyu-stock-widget__lead-head">
            <span className="fuyu-stock-widget__name">{lead.name}</span>
            <span className="fuyu-stock-widget__badge">{marketBadge(lead)}</span>
          </div>
          <div className="fuyu-stock-widget__strip-nums">
            <span className="fuyu-stock-widget__lead-price">{formatPrice(leadQuote?.price ?? null)}</span>
            <span className={`fuyu-stock-widget__pill is-${leadTrend}`}>
              {leadQuote && leadQuote.price !== null ? formatPercent(leadQuote.percent) : "--"}
            </span>
          </div>
          <AreaSpark series={leadSeries} trend={leadTrend} gradId={gradId} height={24} />
        </div>

        {cards.length > 0 ? (
          <div className="fuyu-stock-widget__strip-cards">
            {cards.map((stock) => {
              const quote = quotes[stock.id];
              const trend = trendOf(quote);
              return (
                <div key={stock.id} className={`fuyu-stock-widget__card is-${trend}`}>
                  <span className="fuyu-stock-widget__card-name">{stock.name}</span>
                  <span className="fuyu-stock-widget__card-price">{formatPrice(quote?.price ?? null)}</span>
                  <span className={`fuyu-stock-widget__pill is-${trend}`}>
                    {quote && quote.price !== null ? formatPercent(quote.percent) : "--"}
                  </span>
                </div>
              );
            })}
          </div>
        ) : (
          <div className="fuyu-stock-widget__metrics">
            <div className="fuyu-stock-widget__metric">
              <span>{text.open}</span>
              <strong>{formatPrice(leadQuote?.open ?? null)}</strong>
            </div>
            <div className="fuyu-stock-widget__metric">
              <span>{text.high}</span>
              <strong>{formatPrice(leadQuote?.high ?? null)}</strong>
            </div>
            <div className="fuyu-stock-widget__metric">
              <span>{text.low}</span>
              <strong>{formatPrice(leadQuote?.low ?? null)}</strong>
            </div>
            <div className="fuyu-stock-widget__metric">
              <span>{text.preClose}</span>
              <strong>{formatPrice(leadQuote?.preClose ?? null)}</strong>
            </div>
          </div>
        )}
      </div>
    );
  }

  const tally = tallyQuotes(stocks, quotes);
  const rows = stocks.slice(0, plan.listRows);
  return (
    <div
      className={rootClass}
      role={onOpenPage ? "button" : undefined}
      tabIndex={onOpenPage ? 0 : undefined}
      onClick={() => onOpenPage?.()}
      onKeyDown={activateOnKey(onOpenPage)}
    >
      <div className="fuyu-stock-widget__list-head">
        <span className="fuyu-stock-widget__list-title">
          <StockIcon size={13} />
          <span>{text.title}</span>
        </span>
        <span className="fuyu-stock-widget__list-meta">
          {(tally.up > 0 || tally.down > 0) && (
            <span className="fuyu-stock-widget__tally">
              <span className="fuyu-stock-widget__tally-up">{`↑${tally.up}`}</span>
              <span className="fuyu-stock-widget__tally-down">{`↓${tally.down}`}</span>
            </span>
          )}
          {status !== "idle" && (
            <span className={`fuyu-stock-widget__status is-${status}`} title={text.status[status]}>
              <span className="fuyu-stock-widget__dot" aria-hidden="true" />
            </span>
          )}
        </span>
      </div>
      <ul className="fuyu-stock-widget__rows">
        {rows.map((stock) => {
          const quote = quotes[stock.id];
          const trend = trendOf(quote);
          return (
            <li key={stock.id} className={`fuyu-stock-widget__row is-${trend}`}>
              <span className="fuyu-stock-widget__bar" aria-hidden="true" />
              <span className="fuyu-stock-widget__row-id">
                <span className="fuyu-stock-widget__row-name">{stock.name}</span>
                {plan.showCode && <span className="fuyu-stock-widget__code">{displayCode(stock)}</span>}
              </span>
              {plan.showSpark && (
                <span className="fuyu-stock-widget__row-spark">
                  <MiniSpark series={trends?.[stock.id]} trend={trend} />
                </span>
              )}
              <span className="fuyu-stock-widget__row-price">{formatPrice(quote?.price ?? null)}</span>
              <span className={`fuyu-stock-widget__pill is-${trend}`}>
                {quote && quote.price !== null ? formatPercent(quote.percent) : "--"}
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
