import { useState } from "react";
import { AppWindow, ArrowLeft, Copy, FolderOpen, Hash } from "lucide-react";
import { useTranslation } from "../../i18n";
import { useIslandBack } from "../../lib/island-back/useIslandBack";
import { AgentProviderIcon } from "./AgentProviderIcon";
import { revealAgentSessionFolder, type AgentSessionSummary } from "./api";
import { shownEffort } from "./effortLabels";
import { modelLabel, sessionAge, sessionProject } from "./sessionList";
import { sessionLight } from "./sessionLight";
import { getAgentPhaseLabel, getAgentProviderLabel } from "./status";
import "./AgentSessionDetail.css";

export function isHeadlessCodexCli(session: Pick<AgentSessionSummary, "provider" | "host" | "remoteHost">): boolean {
  if (session.remoteHost || session.provider !== "codex") return false;
  return !session.host || (session.host.name === "Codex CLI" && !session.host.exe);
}

export function AgentSessionDetail({
  session,
  now,
  effortLabels,
  notFound,
  onBack,
  onRetryFocus,
}: {
  session: AgentSessionSummary;
  now: number;
  effortLabels: Record<string, Record<string, string>>;
  notFound: string | null;
  onBack: () => void;
  onRetryFocus: () => void;
}) {
  const t = useTranslation();
  const text = t.agent.sessions;
  const viewText = text.views;
  const [notice, setNotice] = useState<string | null>(null);
  useIslandBack(true, onBack);

  const project = sessionProject(session.cwd);
  const title = session.title ?? project ?? getAgentProviderLabel(session.provider);
  const model = modelLabel(session.model, shownEffort(session.provider, session.effort, effortLabels));
  const light = sessionLight(session);
  const phaseLabel = getAgentPhaseLabel(session.phase, t);
  const age = sessionAge(session.updatedAt, now);
  const cwd = session.cwd;
  const feedback = notice ?? notFound;

  const copy = (value: string) => {
    void navigator.clipboard.writeText(value).then(
      () => setNotice(text.menu.copied),
      (error: unknown) => console.error("Failed to copy session info", error),
    );
  };

  const reveal = () => {
    if (!cwd) return;
    void revealAgentSessionFolder(cwd).catch((error: unknown) => {
      console.error("Failed to reveal the agent session folder", error);
      setNotice(text.menu.revealFailed);
    });
  };

  return (
    <section className="agent-session-detail" aria-label={title}>
      <header className="agent-session-detail__bar">
        <button type="button" className="agent-session-detail__back" data-window-drag="false" onClick={onBack}>
          <ArrowLeft size={13} strokeWidth={2.2} aria-hidden="true" />
          <span>{viewText.backToList}</span>
        </button>
        <span className={`agent-session-detail__badge agent-session-detail__badge--${light}`}>{phaseLabel}</span>
        <span className="agent-session-detail__age">{age}</span>
      </header>
      <div className="agent-session-detail__body">
        <h3 className="agent-session-detail__title">{title}</h3>
        <div className="agent-session-detail__chips">
          <span className="agent-session-detail__chip">
            <AgentProviderIcon provider={session.provider} size={13} />
            <span>{getAgentProviderLabel(session.provider)}</span>
            {session.host && <span className="agent-session-detail__dim">· {session.host.name}</span>}
          </span>
          {model && <span className="agent-session-detail__chip agent-session-detail__chip--mono">{model}</span>}
        </div>
        {cwd && (
          <div className="agent-session-detail__path" title={cwd}>
            <FolderOpen size={12} strokeWidth={2} aria-hidden="true" />
            <span>{cwd}</span>
          </div>
        )}
        {feedback && <p className="agent-session-detail__notice" role="status">{feedback}</p>}
        {session.lastPrompt && (
          <div className="agent-session-detail__block">
            <p className="agent-session-detail__prompt">{text.yourPrompt(session.lastPrompt)}</p>
          </div>
        )}
        <div className="agent-session-detail__console">
          {session.currentTool ? (
            <>
              <div className="agent-session-detail__head">{text.toolCall(session.currentTool.name)}</div>
              {session.currentTool.detail && <code className="agent-session-detail__code">{session.currentTool.detail}</code>}
            </>
          ) : session.lastMessage ? (
            <>
              <div className="agent-session-detail__head">{viewText.latestReply}</div>
              <p className="agent-session-detail__reply">{session.lastMessage}</p>
            </>
          ) : (
            <p className="agent-session-detail__reply agent-session-detail__dim">{phaseLabel}</p>
          )}
        </div>
      </div>
      <footer className="agent-session-detail__foot">
        {cwd && !session.remoteHost && (
          <button type="button" className="agent-session-detail__btn agent-session-detail__btn--primary" data-window-drag="false" onClick={reveal}>
            <FolderOpen size={13} strokeWidth={2} aria-hidden="true" />
            <span>{viewText.openFolder}</span>
          </button>
        )}
        <button type="button" className="agent-session-detail__btn" data-window-drag="false" onClick={onRetryFocus}>
          <AppWindow size={13} strokeWidth={2} aria-hidden="true" />
          <span>{text.menu.focus}</span>
        </button>
        {cwd && (
          <button type="button" className="agent-session-detail__btn" data-window-drag="false" aria-label={text.menu.copyPath} title={text.menu.copyPath} onClick={() => copy(cwd)}>
            <Copy size={13} strokeWidth={2} aria-hidden="true" />
          </button>
        )}
        <button type="button" className="agent-session-detail__btn" data-window-drag="false" aria-label={text.menu.copyId} title={text.menu.copyId} onClick={() => copy(session.sessionId)}>
          <Hash size={13} strokeWidth={2} aria-hidden="true" />
        </button>
      </footer>
    </section>
  );
}
