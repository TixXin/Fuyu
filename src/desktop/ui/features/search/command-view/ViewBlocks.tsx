import { useState } from "react";
import {
  normalizeTone,
  resolveViewText,
  type ControlsViewBlock,
  type MetricViewBlock,
  type ViewAction,
  type ViewBlock,
} from "@fuyu/plugin-view";
import type { ViewLocale } from "./viewModel.ts";
import "./ViewBlocks.css";

type Props = {
  block: ViewBlock;
  locale: ViewLocale;
  onAction: (action: ViewAction, extra?: { value?: string | number | boolean }) => void;
};

function MetricView({ block, locale, onAction }: { block: MetricViewBlock; locale: ViewLocale; onAction: Props["onAction"] }) {
  const tone = normalizeTone(block.tone, "neutral");
  const label = resolveViewText(block.label, locale);
  const value = resolveViewText(block.value, locale);
  const caption = resolveViewText(block.caption, locale);
  const trendText = block.trend ? resolveViewText(block.trend.label, locale) : "";
  const trendMark = block.trend?.direction === "up" ? "▲" : block.trend?.direction === "down" ? "▼" : block.trend ? "●" : "";
  return (
    <section className="search-vblock__metric" aria-label={label || value}>
      {label ? <div className="search-vblock__metric-label">{label}</div> : null}
      <div className="search-vblock__metric-row">
        <strong className={`search-vblock__metric-value search-vblock__tone--${tone}`}>{value}</strong>
        {trendMark ? <span className="search-vblock__metric-trend">{trendMark}{trendText ? ` ${trendText}` : ""}</span> : null}
      </div>
      {caption ? <p className="search-vblock__metric-caption">{caption}</p> : null}
      {typeof block.progress === "number" && Number.isFinite(block.progress) ? (
        <div className="search-vblock__progress" role="progressbar" aria-valuenow={Math.round(block.progress * 100)} aria-valuemin={0} aria-valuemax={100}>
          <span className="search-vblock__progress-fill" style={{ width: `${Math.max(0, Math.min(100, block.progress * 100))}%` }} />
        </div>
      ) : null}
      {block.actions && block.actions.length > 0 ? (
        <div className="search-vblock__actions">
          {block.actions.map((action) => (
            <button
              key={action.id}
              type="button"
              className={`search-view__button${action.primary ? " search-view__button--primary" : ""}${action.destructive ? " search-view__button--destructive" : ""}`}
              onClick={() => onAction(action)}
            >
              {resolveViewText(action.title, locale, action.id)}
            </button>
          ))}
        </div>
      ) : null}
    </section>
  );
}

function ControlsView({ block, locale, onAction }: { block: ControlsViewBlock; locale: ViewLocale; onAction: Props["onAction"] }) {
  const [values, setValues] = useState<Record<string, boolean | number>>({});
  return (
    <div className="search-vblock__controls">
      {block.items.map((item) => {
        const label = resolveViewText(item.label, locale, item.id);
        if (item.kind === "button") {
          return (
            <button
              key={item.id}
              type="button"
              className={`search-view__button${item.action.primary ? " search-view__button--primary" : ""}${item.action.destructive ? " search-view__button--destructive" : ""}`}
              onClick={() => onAction(item.action)}
            >
              {label}
            </button>
          );
        }
        if (item.kind === "toggle") {
          const checked = typeof values[item.id] === "boolean" ? (values[item.id] as boolean) : item.value;
          return (
            <label key={item.id} className="search-vblock__control-row">
              <span className="search-vblock__control-label">{label}</span>
              <input
                className="search-view__checkbox"
                type="checkbox"
                checked={checked}
                onChange={(event) => {
                  const next = event.target.checked;
                  setValues((current) => ({ ...current, [item.id]: next }));
                  onAction(item.action, { value: next });
                }}
              />
            </label>
          );
        }
        const current = typeof values[item.id] === "number" ? (values[item.id] as number) : item.value;
        const step = item.step ?? Math.max((item.max - item.min) / 10, 0.01);
        return (
          <label key={item.id} className="search-vblock__control-row">
            <span className="search-vblock__control-label">{label}</span>
            <input
              className="search-vblock__slider"
              type="range"
              min={item.min}
              max={item.max}
              step={step}
              value={current}
              aria-label={label}
              onChange={(event) => {
                const next = Number(event.target.value);
                setValues((all) => ({ ...all, [item.id]: next }));
                onAction(item.action, { value: next });
              }}
            />
            <span className="search-vblock__control-value">{current}</span>
          </label>
        );
      })}
    </div>
  );
}

export function ViewBlocks({ block, locale, onAction }: Props) {
  if (block.type === "metric") {
    return <MetricView block={block} locale={locale} onAction={onAction} />;
  }
  if (block.type === "controls") {
    return <ControlsView block={block} locale={locale} onAction={onAction} />;
  }
  if (block.type === "stack") {
    const gap = block.gap ?? "md";
    return (
      <div className={`search-vblock__stack search-vblock__stack--${block.direction} search-vblock__gap--${gap}`}>
        {block.children.map((child, index) => (
          <div key={index} className="search-vblock__stack-item">
            <ViewBlocks block={child} locale={locale} onAction={onAction} />
          </div>
        ))}
      </div>
    );
  }
  if (block.type === "list") {
    const items = block.items ?? block.sections?.flatMap((section) => section.items) ?? [];
    return (
      <ul className="search-vblock__list">
        {items.map((item) => {
          const title = resolveViewText(item.title, locale);
          const subtitle = resolveViewText(item.subtitle, locale);
          const primary = item.actions?.find((action) => action.primary) ?? item.actions?.[0];
          return (
            <li key={item.id} className="search-vblock__list-row">
              <div className="search-vblock__list-text">
                <span className="search-vblock__list-title">{title}</span>
                {subtitle ? <span className="search-vblock__list-sub">{subtitle}</span> : null}
              </div>
              {primary ? (
                <button type="button" className="search-view__button" onClick={() => onAction(primary)}>
                  {resolveViewText(primary.title, locale, primary.id)}
                </button>
              ) : null}
            </li>
          );
        })}
      </ul>
    );
  }
  if (block.type === "detail") {
    return <div className="search-vblock__detail-text">{block.markdown}</div>;
  }
  return null;
}
