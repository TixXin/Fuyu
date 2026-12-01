import { ArrowUp, GitPullRequestArrow } from "lucide-react";
import { useErrorText, useTranslation } from "../../../i18n";
import type { AgentSessionSummary } from "../api";
import { openAgentSessionPr, openPullRequestChecks } from "./api";
import { useSessionGit } from "./useSessionGit";
import "./AgentGitActions.css";

export function AgentGitActions({ session, onNotice }: { session: AgentSessionSummary; onNotice: (text: string) => void }) {
  const text = useTranslation().agent.sessions.git;
  const errorText = useErrorText();
  const cwd = session.cwd ?? null;
  const state = useSessionGit(cwd, session.updatedAt);
  if (!cwd || !state) return null;
  const pr = state.pullRequest;
  const report = (error: unknown) => onNotice(errorText(error));

  const openPr = () => {
    const command = state.pushCommand;
    if (!command) {
      openAgentSessionPr(cwd).catch(report);
      return;
    }
    void navigator.clipboard.writeText(command).then(() => onNotice(text.pushFirst(command)), report);
  };

  return (
    <div className="agent-git" role="group" aria-label={text.group(state.branch)}>
      {state.unpushed > 0 && (
        <span className="agent-git__chip" title={text.unpushedTitle(state.unpushed, state.branch)}>
          <ArrowUp size={11} strokeWidth={2.4} aria-hidden="true" />
          {text.unpushed(state.unpushed)}
        </span>
      )}
      {state.canOpenPr && (
        <button className="agent-git__button" type="button" title={text.openPrTitle(state.branch)} onClick={openPr}>
          <GitPullRequestArrow size={12} strokeWidth={2.2} aria-hidden="true" />
          {text.openPr}
        </button>
      )}
      {pr && (
        <button
          className={`agent-git__button agent-git__ci agent-git__ci--${pr.checks}`}
          type="button"
          title={text.viewCiTitle(pr.number, text.checks[pr.checks])}
          onClick={() => void openPullRequestChecks(pr).catch(report)}
        >
          <i className="agent-git__dot" aria-hidden="true" />
          <span className="agent-git__label">
            {[`#${pr.number}`, pr.draft ? text.draft : null, text.viewCi, ""].filter((part) => part !== null).join(" · ")}
            <span className="agent-git__status">{text.checks[pr.checks]}</span>
          </span>
        </button>
      )}
    </div>
  );
}
