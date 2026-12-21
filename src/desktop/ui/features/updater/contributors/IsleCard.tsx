import { ExternalLink } from "lucide-react";
import type { MouseEvent } from "react";
import { useLocale, useTranslation } from "../../../i18n";
import { ContributorAvatar, pickLocalized } from "./ContributorsShared";
import type { IsleNode } from "./types.ts";
import "./IsleCard.css";

type ContributorsText = ReturnType<typeof useTranslation>["settings"]["contributors"];

const CARD_ESTIMATE_PX = 150;
const LABEL_SPACE_PX = 26;

function roleLabelOf(node: IsleNode, locale: "zh-CN" | "en", roles: ContributorsText["roles"]): string {
  if (node.role) return pickLocalized(node.role, locale);
  if (node.kind === "origin") return roles.origin;
  if (node.kind === "maintainer") return roles.maintainer;
  if (node.kind === "core") return roles.core;
  if (node.kind === "code") return roles.code;
  if (node.kind === "group") return roles.group;
  return roles.reporter;
}

function statLabelOf(node: IsleNode, stats: ContributorsText["stats"]): string {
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

interface IsleCardProps {
  node: IsleNode;
  canvasHeight: number;
  pinned: boolean;
  onPointerEnter: () => void;
  onPointerLeave: () => void;
  onOpenLink: (event: MouseEvent<HTMLAnchorElement>) => void;
}

export function IsleCard({ node, canvasHeight, pinned, onPointerEnter, onPointerLeave, onOpenLink }: IsleCardProps) {
  const { locale } = useLocale();
  const text = useTranslation().settings.contributors;
  const halfAvatar = node.size / 2 + 8;
  const below = node.yPx + halfAvatar + LABEL_SPACE_PX + CARD_ESTIMATE_PX <= canvasHeight || node.yPx < CARD_ESTIMATE_PX + halfAvatar;
  const align = node.xPct < 24 ? "start" : node.xPct > 76 ? "end" : "center";
  const top = below ? node.yPx + halfAvatar + (node.showLabel ? LABEL_SPACE_PX : 6) : node.yPx - halfAvatar;
  const stat = statLabelOf(node, text.stats);
  const desc = pickLocalized(node.summary, locale);

  return (
    <div
      className={`contrib-isle-inspector contrib-isle-card contrib-isle-card--${below ? "below" : "above"} contrib-isle-card--${align}`}
      data-inspector-id={node.id}
      data-pinned={pinned ? "true" : "false"}
      role="dialog"
      aria-label={node.name}
      style={{ left: `${node.xPct}%`, top: `${top}px` }}
      onMouseEnter={onPointerEnter}
      onMouseLeave={onPointerLeave}
    >
      <div className="contrib-isle-card__head">
        <ContributorAvatar name={node.name} avatarFile={node.avatar} size={38} />
        <div className="contrib-isle-card__title">
          <span className="contrib-isle-inspector__name">{node.name}</span>
          <span className={chipToneOf(node.kind)}>{roleLabelOf(node, locale, text.roles)}</span>
        </div>
      </div>
      {(stat || node.firstDate) && (
        <div className="contrib-isle-card__meta">
          {stat && <span className="contrib-isle-inspector__stat">{stat}</span>}
          {node.firstDate && <span className="contrib-isle-inspector__date">{text.stats.firstSeen(node.firstDate)}</span>}
        </div>
      )}
      {desc && <div className="contrib-isle-inspector__desc">{desc}</div>}
      {node.githubUrl && (
        <a className="contrib-btn contrib-isle-card__link" href={node.githubUrl} target="_blank" rel="noopener noreferrer" onClick={onOpenLink}>
          <ExternalLink size={13} strokeWidth={1.9} aria-hidden="true" />
          <span>{text.actions.viewGithub}</span>
        </a>
      )}
    </div>
  );
}
