import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

export type AgentChecks = "none" | "pending" | "passing" | "failing";

export type AgentPullRequest = {
  number: number;
  url: string;
  draft: boolean;
  checks: AgentChecks;
};

export type AgentGitState = {
  branch: string;
  onDefaultBranch: boolean;
  unpushed: number;
  pushCommand: string | null;
  canOpenPr: boolean;
  pullRequest: AgentPullRequest | null;
};

export function getAgentSessionGitState(cwd: string, since: number | null) {
  return invoke<AgentGitState | null>("get_agent_session_git_state", { cwd, since: since === null ? null : Math.max(0, Math.floor(since)) });
}

export function openAgentSessionPr(cwd: string) {
  return invoke<void>("open_agent_session_pr", { cwd });
}

export function openPullRequestChecks(pr: AgentPullRequest) {
  return openUrl(`${pr.url.replace(/\/+$/, "")}/checks`);
}
