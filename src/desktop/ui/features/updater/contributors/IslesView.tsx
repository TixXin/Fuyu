import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import appIcon from "../../../../../../docs/assets/logo/app-icon.svg";
import { useLocale, useTranslation } from "../../../i18n";
import { useReducedMotion } from "../../../lib/theme/useReducedMotion";
import { useOpenInBrowser } from "../useOpenInBrowser";
import { BotPills, ContributorAvatar, ContributorsCta, pickLocalized } from "./ContributorsShared";
import { IsleCard } from "./IsleCard";
import { buildIsleLayout } from "./isleLayout.ts";
import type { ContributorsDataset } from "./types.ts";
import "./IslesView.css";

const HIDE_DELAY_MS = 140;

export function IslesView({ dataset }: { dataset: ContributorsDataset }) {
  const { locale } = useLocale();
  const text = useTranslation().settings.contributors;
  const reducedMotion = useReducedMotion();
  const { onClick: onOpenLink } = useOpenInBrowser();
  const oceanRef = useRef<HTMLDivElement | null>(null);
  const [narrow, setNarrow] = useState(false);

  useEffect(() => {
    const el = oceanRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const sync = (width: number) => setNarrow(width > 0 && width < 520);
    sync(el.clientWidth);
    const observer = new ResizeObserver((entries) => {
      const width = entries[0]?.contentRect.width ?? el.clientWidth;
      sync(width);
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const layout = useMemo(() => buildIsleLayout(dataset, narrow), [dataset, narrow]);
  const [hoverId, setHoverId] = useState<string | null>(null);
  const [pinnedId, setPinnedId] = useState<string | null>(null);
  const hideTimer = useRef<number | null>(null);

  const cancelHide = useCallback(() => {
    if (hideTimer.current !== null) window.clearTimeout(hideTimer.current);
    hideTimer.current = null;
  }, []);
  const showFor = useCallback((id: string) => {
    cancelHide();
    setHoverId(id);
  }, [cancelHide]);
  const scheduleHide = useCallback(() => {
    cancelHide();
    hideTimer.current = window.setTimeout(() => setHoverId(null), HIDE_DELAY_MS);
  }, [cancelHide]);

  useEffect(() => cancelHide, [cancelHide]);

  useEffect(() => {
    if (!pinnedId) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setPinnedId(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pinnedId]);

  const activeId = hoverId ?? pinnedId;
  const selected = useMemo(() => layout.nodes.find((node) => node.id === activeId) ?? null, [layout.nodes, activeId]);

  const communityText = pickLocalized(dataset.community, locale);
  const originArc = useMemo(() => {
    if (!layout.originPos || !layout.maintainerPos) return null;
    const x1 = layout.originPos.xPct;
    const y1 = layout.originPos.yPx;
    const x2 = layout.maintainerPos.xPct;
    const y2 = layout.maintainerPos.yPx;
    const cx = (x1 + x2) / 2;
    const cy = Math.max(12, Math.min(y1, y2) - 46);
    return { x1, y1, x2, y2, cx, cy };
  }, [layout]);

  return (
    <div className="contrib-isles" data-reduced-motion={reducedMotion ? "true" : "false"}>
      <section className="contrib-isles__ocean" ref={oceanRef}>
        <div className="contrib-isles__header">
          <div className="contrib-isles__brand">
            <img className="contrib-isles__logo" src={appIcon} alt="" aria-hidden="true" width={30} height={30} draggable={false} />
            <div className="contrib-isles__titles">
              <div className="contrib-isles__title">{text.isles.title}</div>
              <div className="contrib-isles__sub">{text.isles.sub}</div>
            </div>
          </div>
          <div className="contrib-isles__meta">
            <span className="contrib-isles__count">
              {text.isles.countSummary(
                layout.nodes.length,
                dataset.codeContributors.length,
                dataset.reporters.length,
                dataset.groupMembers.length,
              )}
            </span>
            <span className="contrib-isles__guide">{text.isles.hint}</span>
          </div>
        </div>

        <div
          className="contrib-isles__canvas"
          role="group"
          aria-label={text.isles.seaLabel}
          style={{ height: `${layout.heightPx}px` }}
          onClick={(event) => {
            if (event.target === event.currentTarget) setPinnedId(null);
          }}
        >
          {originArc && (
            <svg
              className="contrib-isles__arcs"
              viewBox={`0 0 100 ${layout.heightPx}`}
              preserveAspectRatio="none"
              aria-hidden="true"
            >
              <path
                d={`M ${originArc.x1} ${originArc.y1} Q ${originArc.cx} ${originArc.cy} ${originArc.x2} ${originArc.y2}`}
                fill="none"
                stroke="currentColor"
                strokeWidth="0.4"
                strokeDasharray="1.4 1.4"
              />
            </svg>
          )}

          {layout.nodes.map((node) => {
            const isSelected = selected?.id === node.id;
            const pip = node.kind === "origin"
              ? text.roles.origin
              : node.kind === "maintainer"
                ? text.roles.leadShort
                : node.kind === "core"
                  ? text.roles.coreShort
                  : null;
            return (
              <button
                key={node.id}
                type="button"
                className={`contrib-isle contrib-isle--${node.kind}${isSelected ? " contrib-isle--selected" : ""}`}
                data-isle-id={node.id}
                data-isle-kind={node.kind}
                aria-label={text.isles.selectPerson(node.name)}
                aria-pressed={pinnedId === node.id}
                style={{
                  left: `${node.xPct}%`,
                  top: `${node.yPx}px`,
                  ["--contrib-av-size" as string]: `${node.size}px`,
                  ["--contrib-dur" as string]: `${node.durationSec}s`,
                  ["--contrib-delay" as string]: `${node.delaySec}s`,
                }}
                onMouseEnter={() => showFor(node.id)}
                onMouseLeave={scheduleHide}
                onFocus={() => showFor(node.id)}
                onBlur={scheduleHide}
                onClick={() => setPinnedId((current) => (current === node.id ? null : node.id))}
              >
                <span className="contrib-isle__bob">
                  <span className="contrib-isle__halo">
                    <span className="contrib-isle__dome">
                      <ContributorAvatar name={node.name} avatarFile={node.avatar} size={node.size} />
                    </span>
                    {pip && <span className="contrib-isle__pip">{pip}</span>}
                  </span>
                  <span className="contrib-isle__base" aria-hidden="true" />
                  {(node.showLabel || isSelected) && (
                    <span className="contrib-isle__label">{node.name}</span>
                  )}
                </span>
              </button>
            );
          })}

          {selected && (
            <IsleCard
              key={selected.id}
              node={selected}
              canvasHeight={layout.heightPx}
              pinned={pinnedId === selected.id}
              onPointerEnter={cancelHide}
              onPointerLeave={scheduleHide}
              onOpenLink={onOpenLink}
            />
          )}
        </div>

        <div className="contrib-isles__horizon" aria-hidden="true" />

      </section>

      {(communityText || dataset.bots.length > 0) && (
        <section className="contrib-community-wave">
          {communityText && <div className="contrib-community-wave__text">{communityText}</div>}
          <BotPills bots={dataset.bots} />
        </section>
      )}

      <ContributorsCta />
      <p className="contrib-colophon">{text.colophon(dataset.generatedAt)}</p>
    </div>
  );
}
