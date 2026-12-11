import { useState } from "react";
import { Bell, ChevronDown, ChevronUp, X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { AgentProviderIcon } from "../AgentProviderIcon";
import type { RecentNotice } from "../recentNotices";
import { sessionAge, sessionProject } from "../sessionList";
import { getAgentProviderLabel } from "../status";
import { noticeTone } from "./noticeOptions";
import "./AgentRecentNotices.css";

function previewSnippet(text: string | null) {
  if (!text) return null;
  const line = text.replace(/\s+/g, " ").trim();
  return line.length > 0 ? line : null;
}

export function AgentRecentNotices({
  items,
  now,
  onRecall,
  onDismiss,
  onClear,
}: {
  items: readonly RecentNotice[];
  now: number;
  onRecall: (entry: RecentNotice) => void;
  onDismiss: (key: string) => void;
  onClear: () => void;
}) {
  const t = useTranslation();
  const copy = t.agentNotice;
  const [open, setOpen] = useState(false);

  if (items.length === 0) return null;
  const top = items[0];
  const topTitle = top.session.title ?? sessionProject(top.session.cwd) ?? getAgentProviderLabel(top.session.provider);
  const topSnippet = previewSnippet(top.session.lastMessage);
  const topTone = noticeTone(top.session);
  const extra = items.length - 1;

  return (
    <div className="agent-recent" role="region" aria-label={copy.recentTitle}>
      <div className="agent-recent__bar">
        <button
          className={`agent-recent__lead agent-recent--tone-${topTone}`}
          type="button"
          title={copy.recentOpen}
          onClick={() => onRecall(top)}
        >
          <span className="agent-recent__badge" aria-hidden="true">
            <Bell size={11} strokeWidth={2.2} />
          </span>
          <span className="agent-recent__kind">{copy.recentTitle}</span>
          <AgentProviderIcon provider={top.session.provider} size={13} />
          <span className="agent-recent__title">{topTitle}</span>
          {topSnippet && <span className="agent-recent__snippet">{topSnippet}</span>}
          <span className="agent-recent__age">{sessionAge(top.dismissedAt, now)}</span>
        </button>
        {extra > 0 && (
          <button
            className="agent-recent__more"
            type="button"
            aria-expanded={open}
            aria-label={open ? copy.recentLess : copy.recentMore}
            title={open ? copy.recentLess : copy.recentCount(items.length)}
            onClick={() => setOpen((current) => !current)}
          >
            <span>+{extra}</span>
            {open ? <ChevronUp size={12} strokeWidth={2.2} aria-hidden="true" /> : <ChevronDown size={12} strokeWidth={2.2} aria-hidden="true" />}
          </button>
        )}
        <button
          className="agent-recent__clear"
          type="button"
          aria-label={copy.recentClear}
          title={copy.recentClear}
          onClick={() => {
            setOpen(false);
            onClear();
          }}
        >
          <X size={12} strokeWidth={2.2} aria-hidden="true" />
        </button>
      </div>
      {open && extra > 0 && (
        <ul className="agent-recent__list">
          {items.map((entry) => {
            const title = entry.session.title ?? sessionProject(entry.session.cwd) ?? getAgentProviderLabel(entry.session.provider);
            const snippet = previewSnippet(entry.session.lastMessage);
            const tone = noticeTone(entry.session);
            return (
              <li key={entry.key} className="agent-recent__item">
                <button
                  className={`agent-recent__row agent-recent--tone-${tone}`}
                  type="button"
                  onClick={() => {
                    setOpen(false);
                    onRecall(entry);
                  }}
                >
                  <AgentProviderIcon provider={entry.session.provider} size={13} />
                  <span className="agent-recent__row-title">{title}</span>
                  {snippet && <span className="agent-recent__snippet">{snippet}</span>}
                  <span className="agent-recent__age">{sessionAge(entry.dismissedAt, now)}</span>
                </button>
                <button
                  className="agent-recent__row-close"
                  type="button"
                  aria-label={copy.recentClear}
                  onClick={() => onDismiss(entry.key)}
                >
                  <X size={11} strokeWidth={2.2} aria-hidden="true" />
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
