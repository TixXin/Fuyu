import { useState, type ReactNode } from "react";
import {
  BookOpen,
  Bot,
  CheckSquare,
  Code2,
  GitBranch,
  Globe,
  LayoutGrid,
  MessageCircle,
  PenTool,
  Puzzle,
} from "lucide-react";
import { useLocale, useTranslation } from "../../../i18n";
import type { LocaleCode } from "../../../i18n/types";
import { PROJECT_REPO_URL } from "../projectLinks";
import { useOpenInBrowser } from "../useOpenInBrowser";
import { contributorAvatarUrl } from "./avatars";
import { avatarPaletteIndex, nameInitials } from "./contributorsData.ts";
import type { ContributionType, ContributorBot, LocalizedText } from "./types.ts";
import "./ContributorsShared.css";

export const ISSUES_NEW_URL = `${PROJECT_REPO_URL}/issues/new`;

export function pickLocalized(text: LocalizedText | undefined, locale: LocaleCode): string {
  if (!text) return "";
  return locale === "en" ? text.en || text["zh-CN"] : text["zh-CN"] || text.en;
}

export function ContributionTypeIcon({ type, size = 12 }: { type: "all" | ContributionType; size?: number }) {
  const props = { size, strokeWidth: 1.9, "aria-hidden": true as const };
  switch (type) {
    case "all":
      return <LayoutGrid {...props} />;
    case "code":
      return <Code2 {...props} />;
    case "design":
      return <PenTool {...props} />;
    case "docs":
      return <BookOpen {...props} />;
    case "plugin":
      return <Puzzle {...props} />;
    case "test":
      return <CheckSquare {...props} />;
    case "feedback":
      return <MessageCircle {...props} />;
    case "i18n":
      return <Globe {...props} />;
  }
}

export function ContributorAvatar({
  name,
  avatarFile,
  size,
}: {
  name: string;
  avatarFile: string | null;
  size: number;
}) {
  const url = contributorAvatarUrl(avatarFile);
  const [failedUrl, setFailedUrl] = useState<string | null>(null);
  const showImg = Boolean(url && failedUrl !== url);
  const palette = avatarPaletteIndex(name);
  const style = {
    width: `${size}px`,
    height: `${size}px`,
    fontSize: `${Math.max(10, Math.round(size * 0.36))}px`,
  };

  return (
    <span className="contrib-av" data-palette={palette} style={style}>
      <span className="contrib-av__init" aria-hidden="true">{nameInitials(name)}</span>
      {showImg && (
        <img
          className="contrib-av__img"
          src={url!}
          alt={name}
          loading="lazy"
          decoding="async"
          onError={() => setFailedUrl(url)}
        />
      )}
    </span>
  );
}

export function ContributorsCta({ compact = false }: { compact?: boolean }) {
  const text = useTranslation().settings.contributors.actions;
  const { failed, onClick } = useOpenInBrowser();

  if (compact) {
    return (
      <div className="contrib-cta-actions-wrap">
        <div className="contrib-cta__actions">
          <a
            className="contrib-btn contrib-btn--primary"
            href={PROJECT_REPO_URL}
            target="_blank"
            rel="noopener noreferrer"
            onClick={onClick}
          >
            <GitBranch size={14} strokeWidth={1.9} aria-hidden="true" />
            <span>{text.ctaContribute}</span>
          </a>
          <a
            className="contrib-btn"
            href={ISSUES_NEW_URL}
            target="_blank"
            rel="noopener noreferrer"
            onClick={onClick}
          >
            <MessageCircle size={14} strokeWidth={1.9} aria-hidden="true" />
            <span>{text.ctaFeedback}</span>
          </a>
        </div>
        {failed && <p className="contrib-link-error" role="alert">{text.openFailed}</p>}
      </div>
    );
  }

  return (
    <section className="contrib-cta">
      <div className="contrib-cta__text">
        <div className="contrib-cta__title">{text.ctaTitle}</div>
        <div className="contrib-cta__desc">{text.ctaDesc}</div>
        {failed && <p className="contrib-link-error" role="alert">{text.openFailed}</p>}
      </div>
      <div className="contrib-cta__actions">
        <a
          className="contrib-btn contrib-btn--primary"
          href={PROJECT_REPO_URL}
          target="_blank"
          rel="noopener noreferrer"
          onClick={onClick}
        >
          <GitBranch size={14} strokeWidth={1.9} aria-hidden="true" />
          <span>{text.ctaContribute}</span>
        </a>
        <a
          className="contrib-btn"
          href={ISSUES_NEW_URL}
          target="_blank"
          rel="noopener noreferrer"
          onClick={onClick}
        >
          <MessageCircle size={14} strokeWidth={1.9} aria-hidden="true" />
          <span>{text.ctaFeedback}</span>
        </a>
      </div>
    </section>
  );
}

export function BotPills({
  bots,
  showRole = false,
  prefix,
}: {
  bots: readonly ContributorBot[];
  showRole?: boolean;
  prefix?: ReactNode;
}) {
  const { locale } = useLocale();
  const { onClick } = useOpenInBrowser();

  if (bots.length === 0) return null;

  return (
    <div className="contrib-bot-pills">
      {prefix}
      {bots.map((bot) => (
        <a
          key={bot.id}
          className="contrib-bot-pill"
          href={bot.url}
          target="_blank"
          rel="noopener noreferrer"
          title={pickLocalized(bot.desc, locale)}
          onClick={onClick}
        >
          <Bot size={13} strokeWidth={1.9} aria-hidden="true" />
          <span>{showRole ? `${bot.name} · ${pickLocalized(bot.role, locale)}` : bot.name}</span>
        </a>
      ))}
    </div>
  );
}
