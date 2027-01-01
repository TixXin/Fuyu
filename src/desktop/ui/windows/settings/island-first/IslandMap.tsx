import type { CSSProperties, ReactNode } from "react";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { panelSizeForSettings } from "../../island/pageSize";
import { ISLAND_REGIONS, type IslandRegion } from "./groups";
import "./IslandMap.css";

export function IslandMap({ settings, region, unread, onRegion }: {
  settings: IslandSettings;
  region: IslandRegion;
  unread: ReadonlySet<IslandRegion>;
  onRegion: (region: IslandRegion) => void;
}) {
  const s = useTranslation().settings;
  const text = s.islandFirst;
  const material = settings.appearanceMode === "liquidGlass" ? s.appearance.liquidGlass : s.appearance.classic;
  const values: Partial<Record<IslandRegion, string>> = {
    panel: `${panelSizeForSettings(settings).width} px`,
    display: settings.showCollapsedText ? text.on : text.off,
    place: `${settings.marginY} px`,
    motion: { click: s.expand.click, hover: s.expand.hover, preview: s.expand.preview, edgePush: s.expand.edgePush }[settings.expandTrigger],
    look: `${material} · ${settings.opacity}%`,
  };
  const tag = (id: IslandRegion) => (
    <span className="isf-map__tag">
      {text.regions[id]}
      {values[id] ? <small>{values[id]}</small> : null}
    </span>
  );
  const part = (id: IslandRegion, className: string, children: ReactNode, extra?: { style?: CSSProperties; mirror?: boolean }) => (
    <button
      className={`isf-map__part ${className}${region === id ? " isf-map__part--active" : ""}`}
      type="button"
      data-region={id}
      aria-pressed={region === id}
      aria-hidden={extra?.mirror || undefined}
      tabIndex={extra?.mirror ? -1 : undefined}
      title={text.regionHints[id]}
      style={extra?.style}
      onClick={() => onRegion(id)}
    >
      {children}
      {unread.has(id) && !extra?.mirror ? <span className="isf-map__new" aria-hidden="true" /> : null}
    </button>
  );
  const radius = { borderRadius: `${Math.round(settings.islandCornerRadius * 0.7)}px` };
  return (
    <section className="isf-map" aria-label={text.mapTitle}>
      <header className="isf-map__head">
        <h2>{text.mapTitle}</h2>
        <p>{text.mapHint}</p>
      </header>
      <div className="isf-map__stage">
        {part("place", "isf-map__edge", tag("place"))}
        <div className="isf-map__row">
          {part("wings", "isf-map__wing", <span className="isf-map__tag isf-map__tag--side">{text.regions.wings}</span>)}
          {part("bar", "isf-map__bar", (
            <>
              <span className="isf-map__jelly" aria-hidden="true" />
              {tag("bar")}
              <span className="isf-map__light" aria-hidden="true" />
            </>
          ), { style: radius })}
          {part("wings", "isf-map__wing", <span className="isf-map__tag isf-map__tag--side">{text.regions.wings}</span>, { mirror: true })}
        </div>
        {part("display", "isf-map__display", tag("display"))}
        {part("panel", "isf-map__panel", (
          <>
            {tag("panel")}
            <span className="isf-map__cards" aria-hidden="true"><i /><i /><i /></span>
          </>
        ), { style: radius })}
        {part("motion", "isf-map__motion", tag("motion"))}
        {part("look", "isf-map__look", tag("look"))}
      </div>
      <div className="isf-map__list">
        {ISLAND_REGIONS.map(({ id }) => (
          <button key={id} className={`isf-map__item${region === id ? " isf-map__item--active" : ""}`} type="button" data-region={id} aria-current={region === id || undefined} onClick={() => onRegion(id)}>
            <span className="isf-map__item-name">
              {text.regions[id]}
              {unread.has(id) ? <span className="isf-map__item-new" aria-hidden="true" /> : null}
            </span>
            {values[id] ? <span className="isf-map__item-value">{values[id]}</span> : null}
            <span className="isf-map__item-hint">{text.regionHints[id]}</span>
          </button>
        ))}
      </div>
    </section>
  );
}
