import { useState, type CSSProperties } from "react";
import { useTranslation } from "../../../i18n";
import { statusGroupOf, type StatusGroup } from "../statusGroups";
import {
  effectClasses,
  SessionActivityStrip,
  SessionCardFx,
  SessionHoverWrap,
  SessionModelInline,
  SessionProviderMark,
  SessionStatusSlot,
} from "./SessionItemBits";
import type { SessionViewGroup, SessionViewItem, SessionViewProps } from "./types";
import "./MinimalSessionsView.css";

type MinimalFilter = "all" | "need" | "run" | "done";
type StatusSection = Exclude<StatusGroup, "done">;

const STATUS_SECTIONS: readonly StatusSection[] = ["need", "run", "review"];

function matchesFilter(item: SessionViewItem, filter: MinimalFilter) {
  if (filter === "need") return item.urgent;
  if (filter === "run") return item.active && !item.urgent;
  if (filter === "done") return !item.active;
  return true;
}

function statusSectionOf(item: SessionViewItem): StatusSection | null {
  const group = statusGroupOf(item.session, item.unseen);
  return group === "done" ? null : group;
}

function rootCount(bucket: readonly SessionViewItem[]) {
  return bucket.filter((item) => item.depth === 0).length;
}

function formatFooterPath(cwd: string, remoteHost?: string | null) {
  const full = remoteHost ? `${remoteHost}:${cwd}` : cwd;
  const compact = remoteHost
    ? full
    : cwd
        .replace(/^\/(?:Users|home)\/[^/]+(?=\/|$)/, "~")
        .replace(/^[A-Za-z]:\\Users\\[^\\]+(?=\\|$)/i, "~");
  const cut = Math.max(compact.lastIndexOf("/"), compact.lastIndexOf("\\"));
  if (cut <= 0 || cut === compact.length - 1) return { full, head: compact, tail: "" };
  return { full, head: compact.slice(0, cut), tail: compact.slice(cut) };
}

function groupHeadingLabel(
  group: SessionViewGroup,
  isProjectGroup: boolean,
  text: { thisComputer: string; noProject: string },
) {
  if (group.project) return group.host ? `${group.project} · ${group.host}` : group.project;
  if (group.host) return group.host;
  return isProjectGroup ? text.noProject : text.thisComputer;
}

export function MinimalSessionsView({
  groups,
  byStatus = false,
  items,
  hostDisplay,
  showModel,
  showActivity,
  hasRemoval,
  hasMenu,
  listRef,
  fade,
  headerAction,
  onScroll,
  onKeyDown,
  onContextMenu,
}: SessionViewProps) {
  const t = useTranslation();
  const text = t.agent.sessions;
  const viewText = text.views;
  const [filter, setFilter] = useState<MinimalFilter>("all");
  const [focusedKey, setFocusedKey] = useState<string | null>(null);
  const [hoveredKey, setHoveredKey] = useState<string | null>(null);

  const needCount = items.filter((item) => item.urgent).length;
  const runCount = items.filter((item) => item.active && !item.urgent).length;
  const doneCount = items.filter((item) => !item.active).length;

  const tabs: Array<{ id: MinimalFilter; label: string; count: number; alert?: boolean }> = [
    { id: "all", label: viewText.filterAll, count: items.length },
    ...(needCount > 0 || filter === "need" ? [{ id: "need" as const, label: viewText.filterNeed, count: needCount, alert: needCount > 0 }] : []),
    ...(runCount > 0 || filter === "run" ? [{ id: "run" as const, label: viewText.filterRun, count: runCount }] : []),
    ...(doneCount > 0 || filter === "done" ? [{ id: "done" as const, label: viewText.filterDone, count: doneCount }] : []),
  ];

  const filtered = items.filter((item) => matchesFilter(item, filter));
  const activeKey = focusedKey ?? hoveredKey;
  const footerItem = filtered.find((item) => item.key === activeKey) ?? filtered[0] ?? null;
  const footerPath = footerItem?.session.cwd
    ? formatFooterPath(footerItem.session.cwd, footerItem.session.remoteHost)
    : null;

  const renderRow = (item: SessionViewItem, hideProject: boolean) => {
    const showProject = !hideProject && Boolean(item.project && item.project !== item.title);
    const hasActivity = Boolean(
      (showActivity && (item.session.currentTool || item.session.lastPrompt))
      || item.session.lastMessage
      || item.showPhase,
    );
    const showLine2 = Boolean(item.notFound || (item.active && (hasActivity || item.statusParts.length > 0)));
    const button = (
      <button
        type="button"
        className={`agent-session agent-minimal__row${item.active ? " agent-minimal__row--active" : " agent-minimal__row--done"} agent-session--${item.session.phase} ${effectClasses(item, "off", false)}`}
        onFocus={() => setFocusedKey(item.key)}
        onBlur={() => setFocusedKey((current) => (current === item.key ? null : current))}
        onClick={item.onOpen}
      >
        <SessionCardFx effects="off" orbit={item.orbit} />
        <SessionStatusSlot item={item} />
        <span className="agent-minimal__body">
          <span className="agent-minimal__line1">
            {showProject && (
              <>
                <span className="agent-minimal__proj" title={item.project!}>{item.project}</span>
                <span className="agent-minimal__sep" aria-hidden="true">/</span>
              </>
            )}
            {item.session.remoteHost && <span className="agent-v__remote">{item.session.remoteHost}</span>}
            <span className="agent-v__title">{item.title}</span>
            {showModel && item.active && <SessionModelInline item={item} />}
            <span className="agent-v__trailing">
              <SessionProviderMark item={item} hostDisplay={hostDisplay} size={13} />
              <span className="agent-session__time">
                {item.showAge && <span className="agent-session__age">{item.age}</span>}
              </span>
            </span>
          </span>
          {showLine2 && (
            <span className="agent-minimal__line2">
              {item.notFound ? (
                <span className="agent-session__not-found" role="status">{item.notFound}</span>
              ) : (
                <>
                  {hasActivity && <SessionActivityStrip item={item} showActivity={showActivity} minimal />}
                  {item.statusParts.length > 0 && (
                    <span className="agent-minimal__status">{item.statusParts}</span>
                  )}
                </>
              )}
            </span>
          )}
        </span>
      </button>
    );

    return (
      <li
        key={item.key}
        data-session-key={item.key}
        className={item.depth ? "agent-session-child" : undefined}
        style={item.depth ? ({ "--child-depth": item.depth } as CSSProperties) : undefined}
        onMouseEnter={() => setHoveredKey(item.key)}
        onMouseLeave={() => setHoveredKey((current) => (current === item.key ? null : current))}
      >
        <SessionHoverWrap item={item}>{button}</SessionHoverWrap>
        {item.subagents}
        {item.menu}
        {item.archive}
      </li>
    );
  };

  const renderRows = () => {
    if (filtered.length === 0) {
      return <li className="agent-v__empty-filter">{viewText.filterEmpty}</li>;
    }

    if (byStatus && filter === "all") {
      const buckets: Record<StatusGroup, SessionViewItem[]> = { need: [], run: [], review: [], done: [] };
      let current: SessionViewItem[] = buckets.run;
      for (const item of filtered) {
        if (item.depth === 0) {
          const section = statusSectionOf(item);
          current = section ? buckets[section] : buckets.done;
        }
        current.push(item);
      }
      return (
        <>
          {STATUS_SECTIONS.filter((section) => buckets[section].length > 0).map((section) => [
            <li key={`section:${section}`} data-session-key={`section:${section}`} className="agent-minimal__group">
              <span>{viewText.statusSections[section](rootCount(buckets[section]))}</span>
            </li>,
            ...buckets[section].map((item) => renderRow(item, false)),
          ])}
          {buckets.done.length > 0 && [
            <li key="section:done" data-session-key="section:done" className="agent-minimal__group">
              <span>{viewText.recentDone(rootCount(buckets.done))}</span>
            </li>,
            ...buckets.done.map((item) => renderRow(item, false)),
          ]}
        </>
      );
    }

    if (groups.some((group) => group.heading)) {
      const isProjectGroup = groups.some((group) => group.project !== null);
      return groups.flatMap((group) => {
        const visible = group.items.filter((item) => matchesFilter(item, filter));
        if (visible.length === 0) return [];
        const hideProject = Boolean(group.heading && group.project);
        const heading = group.heading ? (
          <li key={`group:${group.key}`} data-session-key={`group:${group.key}`} className="agent-minimal__group">
            <span>{groupHeadingLabel(group, isProjectGroup, text)}</span>
            <span className="agent-minimal__group-count">{rootCount(visible)}</span>
          </li>
        ) : null;
        return [...(heading ? [heading] : []), ...visible.map((item) => renderRow(item, hideProject))];
      });
    }

    return filtered.map((item) => renderRow(item, false));
  };

  return (
    <div className="agent-view agent-view--minimal">
      <div className="agent-v__bar agent-minimal__bar" role="tablist" aria-label={text.title}>
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={filter === tab.id}
            className={`agent-minimal__tab${filter === tab.id ? " agent-minimal__tab--on" : ""}${tab.alert ? " agent-minimal__tab--alert" : ""}`}
            onClick={() => setFilter(tab.id)}
          >
            <span>{tab.label}</span>
            <span className="agent-minimal__tab-count">{tab.count}</span>
          </button>
        ))}
        {headerAction && <span className="agent-v__bar-end">{headerAction}</span>}
      </div>
      <ul
        ref={listRef}
        className={`agent-sessions__list agent-sessions__list--minimal${hasRemoval ? " agent-sessions__list--archivable" : ""}${hasMenu ? " agent-sessions__list--menu" : ""}`}
        data-fade-top={fade.top || undefined}
        data-fade-bottom={fade.bottom || undefined}
        onScroll={onScroll}
        onKeyDown={onKeyDown}
        onContextMenu={onContextMenu}
      >
        {renderRows()}
      </ul>
      <div className="agent-minimal__footer" aria-hidden="true">
        <span className="agent-minimal__cwd" title={footerPath?.full}>
          {footerPath && (
            <>
              <span className="agent-minimal__cwd-head">{footerPath.head}</span>
              {footerPath.tail && <span className="agent-minimal__cwd-tail">{footerPath.tail}</span>}
            </>
          )}
        </span>
        <span className={`agent-minimal__keys${focusedKey ? " agent-minimal__keys--active" : ""}`}>
          <span><kbd>↵</kbd>{viewText.keyFocus}</span>
          {hasRemoval && <span><kbd>⌫</kbd>{viewText.keyArchive}</span>}
        </span>
      </div>
    </div>
  );
}
