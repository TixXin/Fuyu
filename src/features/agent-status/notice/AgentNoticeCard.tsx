import { useContext, type CSSProperties, type KeyboardEvent, type MouseEvent, type ReactNode, type Ref } from "react";
import { ArrowUpRight, Maximize2, Minimize2 } from "lucide-react";
import { IslandHoverCard, type HoverCardLine } from "../../../components/IslandHoverCard";
import { AgentProviderIcon } from "../AgentProviderIcon";
import { SessionLightStyleContext } from "../SessionLightMark";
import { NoticeBrand, NoticeJelly, noticeMood } from "./NoticeJelly";
import type { AgentNoticeScrollbar, AgentNoticeStyle } from "../agentSettings";
import type { AgentNoticeTone } from "./noticeOptions";
import "./AgentNoticeCard.css";

const HOVER_DELAY_MS = 600;
const INTERACTIVE = "button, a, input, textarea, fieldset, .agent-notice-message__thumb";

export type AgentNoticeCorner = { label: string; onClick: () => void };
export type AgentNoticeExpand = { expanded: boolean; label: string; onClick: () => void };

function hasSelectedText() {
  const selection = window.getSelection();
  return Boolean(selection && !selection.isCollapsed && selection.toString().length > 0);
}

export type AgentNoticeCardProps = {
  noticeStyle: AgentNoticeStyle;
  tone: AgentNoticeTone;
  provider: string;
  headline: string;
  state: string;
  title: string;
  titlePrefix?: string | null;
  scrollbar: AgentNoticeScrollbar;
  count?: string | null;
  icon?: ReactNode;
  compacting?: boolean;
  meta?: ReactNode;
  body?: ReactNode;
  actions?: ReactNode;
  hoverLines?: readonly HoverCardLine[] | null;
  onOpen?: (() => void) | null;
  corner?: AgentNoticeCorner | null;
  expand?: AgentNoticeExpand | null;
  role?: "alertdialog" | "group";
  ariaLabel: string;
  cardRef?: Ref<HTMLElement>;
  className?: string;
};

export function AgentNoticeCard(props: AgentNoticeCardProps) {
  const { noticeStyle, tone, provider, headline, state, title, titlePrefix, scrollbar, count, icon: iconOverride, compacting = false, meta, body, actions, hoverLines, onOpen, corner, expand, role = "group", ariaLabel, cardRef, className } = props;
  const open = (event: MouseEvent<HTMLElement>) => {
    if (!onOpen || hasSelectedText() || (event.target instanceof Element && event.target.closest(INTERACTIVE))) return;
    onOpen();
  };
  const openByKey = (event: KeyboardEvent<HTMLElement>) => {
    if (!onOpen || event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
    event.preventDefault();
    onOpen();
  };
  const titleText = (
    <span className="agent-notice__title" title={title}>
      {titlePrefix ? <span className="agent-notice__title-prefix">{titlePrefix} · </span> : null}
      {title}
    </span>
  );
  const countChip = count ? <span className="agent-notice__count">{count}</span> : null;
  const cornerActions = corner || expand ? (
    <span className="agent-notice__corner-actions">
      {expand ? (
        <button
          className={`agent-notice__corner agent-notice__expand${expand.expanded ? " agent-notice__expand--active" : ""}`}
          type="button"
          aria-label={expand.label}
          aria-pressed={expand.expanded}
          title={expand.label}
          onClick={expand.onClick}
        >
          {expand.expanded ? <Minimize2 size={13} strokeWidth={2.2} aria-hidden="true" /> : <Maximize2 size={13} strokeWidth={2.2} aria-hidden="true" />}
        </button>
      ) : null}
      {corner ? (
        <button className="agent-notice__corner" type="button" aria-label={corner.label} title={corner.label} onClick={corner.onClick}>
          <ArrowUpRight size={14} strokeWidth={2.2} aria-hidden="true" />
        </button>
      ) : null}
    </span>
  ) : null;
  const stateText = <span className="agent-notice__state">{state}</span>;
  const jelly = useContext(SessionLightStyleContext) === "mark";
  const brand = jelly && noticeStyle === "compact" ? <NoticeBrand provider={provider} /> : null;
  const icon = (size: number) => iconOverride ?? (jelly ? <NoticeJelly mood={noticeMood(tone, compacting)} provider={provider} size={noticeStyle === "wings" ? "band" : size > 16 ? "card" : "row"} /> : (
    <span className="agent-notice__icon" style={{ "--notice-icon": `${size}px` } as CSSProperties}>
      <AgentProviderIcon provider={provider} size={size} />
    </span>
  ));
  const bodyBlock = body || meta ? <div className="agent-notice__body">{meta}{body}</div> : null;

  let content: ReactNode;
  if (noticeStyle === "wings") {
    content = (
      <>
        <div className="agent-notice__band">
          {icon(16)}
          {tone === "working" ? titleText : <span className="agent-notice__spacer" />}
          {stateText}
          {countChip}
          {cornerActions}
        </div>
        <div className="agent-notice__drop">
          {tone === "working" ? null : titleText}
          {bodyBlock}
          {actions}
        </div>
      </>
    );
  } else if (noticeStyle === "compact") {
    content = (
      <>
        <div className="agent-notice__row">
          {icon(16)}
          {titleText}
          {stateText}
          {brand}
          {countChip}
          {cornerActions}
        </div>
        {bodyBlock}
        {actions}
      </>
    );
  } else {
    content = (
      <>
        <div className="agent-notice__main">
          {icon(26)}
          <div className="agent-notice__content">
            <div className="agent-notice__row">
              <span className="agent-notice__headline">{headline}</span>
              {countChip}
              {cornerActions}
            </div>
            {titleText}
            {bodyBlock}
          </div>
        </div>
        {actions}
      </>
    );
  }

  const card = (
    <section
      ref={cardRef}
      className={`agent-notice agent-notice--${noticeStyle} agent-notice--tone-${tone}${scrollbar === "always" ? " agent-notice--scrollbar-always" : ""}${onOpen ? " agent-notice--opens" : ""}${className ? ` ${className}` : ""}`}
      role={role}
      aria-label={ariaLabel}
      tabIndex={onOpen ? 0 : undefined}
      onClick={open}
      onKeyDown={openByKey}
    >
      {content}
    </section>
  );
  if (!hoverLines?.length) return card;
  return (
    <IslandHoverCard lines={hoverLines} delayMs={HOVER_DELAY_MS} alignTo=":scope" anchorClassName="agent-notice-hover" cardClassName="agent-session-hover-card">
      {card}
    </IslandHoverCard>
  );
}
