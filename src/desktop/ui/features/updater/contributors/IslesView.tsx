import { useEffect, useMemo, useRef, useState } from "react";
import { ExternalLink } from "lucide-react";
import appIcon from "../../../../../../docs/assets/logo/app-icon.svg";
import { useLocale, useTranslation } from "../../../i18n";
import { useReducedMotion } from "../../../lib/theme/useReducedMotion";
import { useOpenInBrowser } from "../useOpenInBrowser";
import { BotPills, ContributorAvatar, ContributorsCta, pickLocalized } from "./ContributorsShared";
import { buildIsleLayout } from "./isleLayout.ts";
import type { ContributorsDataset, IsleNode } from "./types.ts";
import "./IslesView.css";

function roleLabelOf(node: IsleNode, locale: "zh-CN" | "en", roles: ReturnType<typeof useTranslation>["settings"]["contributors"]["roles"]): string {
  if (node.role) return pickLocalized(node.role, locale);
  if (node.kind === "origin") return roles.origin;
  if (node.kind === "maintainer") return roles.maintainer;
  if (node.kind === "core") return roles.core;
  if (node.kind === "code") return roles.code;
  if (node.kind === "group") return roles.group;
  return roles.reporter;
}

function statLabelOf(node: IsleNode, stats: ReturnType<typeof useTranslation>["settings"]["contributors"]["stats"]): string {
  if (node.commits > 0 && node.issues > 0) return stats.commitsAndIssues(node.commits, node.issues);
  if (node.commits > 0) return stats.commits(node.commits);
  if (node.issues > 0) return stats.issues(node.issues);
  if (node.feedback > 0) return stats.feedback(node.feedback);
  return "";
}

function chipToneOf(kind: IsleNode["kind"]): string {
  if (kind === "origin") return "contrib-role-chip contrib-role-chip--origin";
  if (kind === "core") return "contrib-role-chip contrib-role-chip--core";
  if (kind === "reporter") return "contrib-role-chip contrib-role-chip--reporter";
  if (kind === "group") return "contrib-role-chip contrib-role-chip--group";
  return "contrib-role-chip";
}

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
  const defaultId = layout.nodes[0]?.id ?? "";
  const [selectedId, setSelectedId] = useState<string>(defaultId);

  const selected = useMemo(
    () => layout.nodes.find((node) => node.id === selectedId) ?? layout.nodes[0] ?? null,
    [layout.nodes, selectedId],
  );

  const communityText = pickLocalized(dataset.community, locale);
  const selectedDesc = selected ? pickLocalized(selected.summary, locale) : "";
  const selectedStat = selected ? statLabelOf(selected, text.stats) : "";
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
                aria-pressed={isSelected}
                title={node.name}
                style={{
                  left: `${node.xPct}%`,
                  top: `${node.yPx}px`,
                  ["--contrib-av-size" as string]: `${node.size}px`,
                  ["--contrib-dur" as string]: `${node.durationSec}s`,
                  ["--contrib-delay" as string]: `${node.delaySec}s`,
                }}
                onMouseEnter={() => setSelectedId(node.id)}
                onFocus={() => setSelectedId(node.id)}
                onClick={() => setSelectedId(node.id)}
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
        </div>

        <div className="contrib-isles__horizon" aria-hidden="true" />

        {selected && (
          <div className="contrib-isle-inspector" data-inspector-id={selected.id} aria-live="polite">
            <div className="contrib-isle-inspector__main">
              <ContributorAvatar name={selected.name} avatarFile={selected.avatar} size={44} />
              <div className="contrib-isle-inspector__body">
                <div className="contrib-isle-inspector__head">
                  <span className="contrib-isle-inspector__name">{selected.name}</span>
                  <span className={chipToneOf(selected.kind)}>{roleLabelOf(selected, locale, text.roles)}</span>
                  {selectedStat && <span className="contrib-isle-inspector__stat">{selectedStat}</span>}
                  {selected.firstDate && (
                    <span className="contrib-isle-inspector__date">{text.stats.firstSeen(selected.firstDate)}</span>
                  )}
                </div>
                {selectedDesc && <div className="contrib-isle-inspector__desc">{selectedDesc}</div>}
              </div>
            </div>
            {selected.githubUrl && (
              <a
                className="contrib-btn"
                href={selected.githubUrl}
                target="_blank"
                rel="noopener noreferrer"
                onClick={onOpenLink}
              >
                <ExternalLink size={13} strokeWidth={1.9} aria-hidden="true" />
                <span>{text.actions.viewGithub}</span>
              </a>
            )}
          </div>
        )}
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
