import { AGENT_DISPLAY_NAMES } from "../../../../../packages/mobile-client/src/agentNames.mjs";

type AgentInfo = { label: string; statusLight: boolean; remote: boolean };

export const AGENTS = {
  codex: { label: AGENT_DISPLAY_NAMES.codex, statusLight: true, remote: true },
  claudeCode: { label: AGENT_DISPLAY_NAMES.claudeCode, statusLight: true, remote: true },
  workbuddy: { label: AGENT_DISPLAY_NAMES.workbuddy, statusLight: true, remote: false },
  antigravity: { label: AGENT_DISPLAY_NAMES.antigravity, statusLight: true, remote: true },
  dsh: { label: AGENT_DISPLAY_NAMES.dsh, statusLight: true, remote: true },
  opencode: { label: AGENT_DISPLAY_NAMES.opencode, statusLight: false, remote: false },
  qoder: { label: AGENT_DISPLAY_NAMES.qoder, statusLight: true, remote: false },
  codebuddy: { label: AGENT_DISPLAY_NAMES.codebuddy, statusLight: true, remote: false },
  qwen: { label: AGENT_DISPLAY_NAMES.qwen, statusLight: true, remote: false },
  trae: { label: AGENT_DISPLAY_NAMES.trae, statusLight: true, remote: false },
  traeCn: { label: AGENT_DISPLAY_NAMES.traeCn, statusLight: true, remote: false },
  zcode: { label: AGENT_DISPLAY_NAMES.zcode, statusLight: true, remote: false },
  kimiCode: { label: AGENT_DISPLAY_NAMES.kimiCode, statusLight: true, remote: false },
  mimo: { label: AGENT_DISPLAY_NAMES.mimo, statusLight: false, remote: false },
  grok: { label: AGENT_DISPLAY_NAMES.grok, statusLight: true, remote: false },
  copilot: { label: AGENT_DISPLAY_NAMES.copilot, statusLight: true, remote: false },
  droid: { label: AGENT_DISPLAY_NAMES.droid, statusLight: true, remote: false },
  pi: { label: AGENT_DISPLAY_NAMES.pi, statusLight: true, remote: true },
  cursor: { label: AGENT_DISPLAY_NAMES.cursor, statusLight: true, remote: false },
  doubao: { label: AGENT_DISPLAY_NAMES.doubao, statusLight: false, remote: false },
  hermes: { label: AGENT_DISPLAY_NAMES.hermes, statusLight: false, remote: false },
} as const satisfies Record<string, AgentInfo>;

export type SessionProvider = keyof typeof AGENTS;

type Having<Flag extends "statusLight" | "remote"> = {
  [Provider in SessionProvider]: (typeof AGENTS)[Provider][Flag] extends true ? Provider : never;
}[SessionProvider];

export type AgentProvider = Having<"statusLight">;
export type RemoteProvider = Having<"remote">;

export const SESSION_PROVIDERS = Object.keys(AGENTS) as SessionProvider[];

export const AGENT_PROVIDERS = SESSION_PROVIDERS.filter(
  (provider): provider is AgentProvider => AGENTS[provider].statusLight,
);

export const REMOTE_PROVIDERS = SESSION_PROVIDERS.filter(
  (provider): provider is RemoteProvider => AGENTS[provider].remote,
);

export function isRemoteProvider(provider: string | undefined): provider is RemoteProvider {
  return REMOTE_PROVIDERS.some((known) => known === provider);
}
