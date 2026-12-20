import { Fragment, useState, type CSSProperties } from "react";
import { ArrowUpRight, Check, MessageSquareText, Terminal } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { isTestSession } from "../testNotice";
import { effectClasses, SessionHoverWrap, SessionProviderMark, SessionStatusSlot } from "./SessionItemBits";
import {
  onyxCardActionText,
  onyxCardProgress,
  onyxCardState,
  onyxCardTokens,
  onyxCompactDuration,
  onyxDetailProgressText,
  onyxFooterCounts,
  type OnyxCardState,
} from "./onyxSessionState";
import type { SessionViewItem, SessionViewProps } from "./types";
import "./OnyxFocusedSessionsView.css";

type FocusedFilter = "all" | "need" | "run" | "done";

function onyxStatusWord(
  state: OnyxCardState,
  item: SessionViewItem,
  states: Record<OnyxCardState, string>,
): string {
  if (item.session.compacting) return item.phaseLabel;
  if (state === "waiting") return item.phaseLabel;
  return states[state];
}

export function OnyxFocusedSessionsView({
  items,
  hostDisplay,
  showModel,
  showActivity,
  hasRemoval,
  hasMenu,
  listRef,
  fade,
  headerAction,
  now,
  onScroll,
  onKeyDown,
  onContextMenu,
}: SessionViewProps) {
  const t = useTranslation();
  const text = t.agent.sessions;
  const viewText = text.views;
  const onyxText = text.onyx;
  const [filter, setFilter] = useState<FocusedFilter>("all");
  const [expandedKey, setExpandedKey] = useState<string | null>(null);

  const needCount = items.filter((item) => item.urgent).length;
  const runCount = items.filter((item) => item.active && !item.urgent).length;
  const doneCount = items.filter((item) => !item.active).length;

  const filtered = items.filter((item) => {
    if (filter === "need") return item.urgent;
    if (filter === "run") return item.active && !item.urgent;
    if (filter === "done") return !item.active;
    return true;
  });

  const footerParts = onyxFooterCounts(filtered);
  const currentNow = now ?? Date.now();

  const tabs: Array<{ id: FocusedFilter; label: string; count: number; alert?: boolean }> = [
    { id: "all", label: viewText.filterAll, count: items.length },
    { id: "need", label: viewText.filterNeed, count: needCount, alert: needCount > 0 },
    { id: "run", label: viewText.filterRun, count: runCount },
    { id: "done", label: viewText.filterDone, count: doneCount },
  ];

  const renderCard = (item: SessionViewItem) => {
    const state = onyxCardState(item.session, item.light);
    const statusWord = onyxStatusWord(state, item, onyxText.states);
    const hasParticles = state === "thinking" || state === "working";
    const progress = onyxCardProgress(item.session);
    const isExpanded = expandedKey === item.key;
    const actionText = onyxCardActionText(item.session, showActivity, text.yourPrompt);
    const tokenSize = onyxCardTokens(item.session.contextTokens);
    const tokenText = tokenSize ? onyxText.tokensShort(tokenSize) : null;
    const timeText = onyxCompactDuration(item.session, currentNow, item.age);
    const progressText = onyxDetailProgressText(item.session, statusWord);
    const tool = showActivity ? item.session.currentTool : null;
    const todos = item.session.todos && item.session.todos.total > 0 ? item.session.todos : null;
    const todoPercent = todos ? Math.min(100, Math.round((todos.done / todos.total) * 100)) : 0;

    const cardClass = [
      "agent-session",
      "agent-focused__row",
      "onyx-card",
      `onyx-card--${state}`,
      isExpanded ? "onyx-card--selected" : "",
      hasParticles ? (progress.known ? "onyx-card--known-progress" : "onyx-card--unknown-progress") : "",
      `agent-session--${item.session.phase}`,
      effectClasses(item, "off", false),
    ].filter(Boolean).join(" ");

    const cardButton = (
      <button
        type="button"
        aria-expanded={isExpanded}
        className={cardClass}
        style={hasParticles ? ({ "--progress": `${progress.percent}%` } as CSSProperties) : undefined}
        onClick={() => setExpandedKey((current) => (current === item.key ? null : item.key))}
        onDoubleClick={item.onOpen}
      >
        {hasParticles && <span className="onyx-card__effect" aria-hidden="true" />}
        <span className="onyx-card__body">
          <span className="onyx-card__lead">
            {state === "completed" ? (
              <span className="onyx-card__check" role="img" aria-label={item.lightText} title={item.lightText}>
                <Check size={12} strokeWidth={2.6} aria-hidden="true" />
              </span>
            ) : (
              <SessionStatusSlot item={item} />
            )}
          </span>
          <span className="onyx-card__left">
            <span className="onyx-card__title-row">
              {item.session.remoteHost && <span className="agent-v__remote">{item.session.remoteHost}</span>}
              <span className="agent-v__title onyx-card__title">{item.title}</span>
            </span>
            <span className="onyx-card__activity">
              <span className="onyx-card__status">{statusWord}</span>
              {item.notFound ? (
                <>
                  <span className="onyx-card__sep" aria-hidden="true">·</span>
                  <span className="agent-session__not-found" role="status">{item.notFound}</span>
                </>
              ) : actionText ? (
                <>
                  <span className="onyx-card__sep" aria-hidden="true">·</span>
                  <span className="onyx-card__action">{actionText}</span>
                </>
              ) : null}
            </span>
          </span>
          <span className="onyx-card__right">
            <span className="onyx-card__meta-top">
              {showModel && item.model && (
                <>
                  <span className="onyx-card__model" title={item.pillTitle || item.model}>{item.model}</span>
                  <i className="onyx-card__pipe" aria-hidden="true" />
                </>
              )}
              <span className="agent-session__time">
                <span className="agent-session__age">{timeText}</span>
              </span>
              <SessionProviderMark item={item} hostDisplay={hostDisplay} size={14} />
            </span>
            {tokenText && <span className="onyx-card__tokens">{tokenText}</span>}
          </span>
        </span>
      </button>
    );

    return (
      <li
        key={item.key}
        data-session-key={item.key}
        className={item.depth ? "agent-session-child" : undefined}
        style={item.depth ? ({ "--child-depth": item.depth } as CSSProperties) : undefined}
      >
        <SessionHoverWrap item={item}>{cardButton}</SessionHoverWrap>
        {isExpanded && (
          <div className={`onyx-detail onyx-detail--${state}`}>
            <div className="onyx-detail__head">
              <span className="onyx-detail__title">
                <MessageSquareText size={13} strokeWidth={2} aria-hidden="true" />
                <span>{onyxText.progress}</span>
              </span>
              {!isTestSession(item.session) && (
                <button type="button" className="onyx-detail__open" onClick={item.onOpen}>
                  <span>{onyxText.openConversation}</span>
                  <ArrowUpRight size={12} strokeWidth={2.2} aria-hidden="true" />
                </button>
              )}
            </div>
            <p className="onyx-detail__body">{progressText}</p>
            {todos && (
              <div className="onyx-detail__todos">
                <span className="onyx-detail__todos-text">
                  {todos.current && todos.current !== progressText
                    ? `${text.todos(todos.done, todos.total)} · ${todos.current}`
                    : text.todos(todos.done, todos.total)}
                </span>
                <span className="onyx-detail__todos-bar" aria-hidden="true">
                  <i style={{ width: `${todoPercent}%` }} />
                </span>
              </div>
            )}
            {tool && (
              <div className="onyx-command">
                <div className="onyx-command__head">
                  <span className="onyx-command__label">
                    <Terminal size={11} strokeWidth={2} aria-hidden="true" />
                    <span>{onyxText.command}</span>
                    {tool.detail && <span className="onyx-command__tool">{tool.name}</span>}
                  </span>
                  <span className="onyx-command__status">{statusWord}</span>
                </div>
                <pre className="onyx-command__code">
                  <code>{tool.detail || tool.name}</code>
                </pre>
              </div>
            )}
          </div>
        )}
        {item.subagents}
        {item.menu}
        {item.archive}
      </li>
    );
  };

  return (
    <div className="agent-view agent-view--focused agent-view--onyx">
      <div className="agent-v__bar" role="tablist" aria-label={text.title}>
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={filter === tab.id}
            className={`agent-v__tab${filter === tab.id ? " agent-v__tab--on" : ""}`}
            onClick={() => setFilter(tab.id)}
          >
            <span>{tab.label}</span>
            <span className={`agent-v__count${tab.alert ? " agent-v__count--alert" : ""}`}>{tab.count}</span>
          </button>
        ))}
        {headerAction && <span className="agent-v__bar-end">{headerAction}</span>}
      </div>
      <ul
        ref={listRef}
        className={`agent-sessions__list agent-sessions__list--focused onyx-card-list${hasRemoval ? " agent-sessions__list--archivable" : ""}${hasMenu ? " agent-sessions__list--menu" : ""}`}
        data-fade-top={fade.top || undefined}
        data-fade-bottom={fade.bottom || undefined}
        onScroll={onScroll}
        onKeyDown={onKeyDown}
        onContextMenu={onContextMenu}
      >
        {filtered.length === 0 ? (
          <li className="agent-v__empty-filter">{viewText.filterEmpty}</li>
        ) : (
          filtered.map(renderCard)
        )}
      </ul>
      <footer className="onyx-footer" aria-label={onyxText.footerLabel}>
        <span className="onyx-footer__total">{onyxText.sessionCount(filtered.length)}</span>
        {footerParts.length > 0 && (
          <span className="onyx-footer__states">
            {footerParts.map((part, index) => (
              <Fragment key={part.state}>
                {index > 0 && <span className="onyx-footer__sep" aria-hidden="true">·</span>}
                <span className="onyx-footer__state">{onyxText.stateCount[part.state](part.count)}</span>
              </Fragment>
            ))}
          </span>
        )}
      </footer>
    </div>
  );
}
