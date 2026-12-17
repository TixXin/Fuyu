import type { ServiceDefinition } from "../define.mjs";

export type AgentControlTier = "L1" | "L2" | "L3";

export interface AgentControlCapabilitiesParams {
  provider: string;
  sessionId: string;
}

export interface AgentControlCapabilities {
  provider: string;
  sessionId: string;
  controlTier: AgentControlTier;
  canReadHistory: boolean;
  canApprove: boolean;
  canSendPrompt: boolean;
  canSwitchEffort: boolean;
  effortOptions?: string[];
  permissionModes?: AgentPermissionMode[];
  canInterrupt?: boolean;
  needsUnlock: boolean;
  channel?: string;
  adapterId?: string;
  bringsToFront?: boolean;
  canSteer?: boolean;
  needsDesktopControl?: boolean;
  reasonCode?: string;
}

export type AgentPermissionMode = "default" | "acceptEdits" | "plan";

export interface AgentSendPromptParams {
  provider: string;
  sessionId: string;
  text: string;
  effort?: string;
  model?: string;
  permissionMode?: AgentPermissionMode;
  allowForegroundFallback?: boolean;
  steer?: boolean;
}

export interface AgentSendPromptResult {
  accepted: boolean;
  tierUsed: "L1" | "L2" | null;
  mode?: string;
  errorCode?: string;
  message?: string;
}

export interface AgentInterruptResult {
  stopped: boolean;
  mode?: string;
  errorCode?: string;
  message?: string;
}

export type AgentSlashCommandSource = "builtin" | "project" | "user";

export interface AgentSlashCommand {
  name: string;
  description: string;
  descriptions?: { "zh-CN": string; en: string };
  source: AgentSlashCommandSource;
}

export interface AgentSlashCommandsResult {
  provider: string;
  sessionId: string;
  commands: AgentSlashCommand[];
}

export interface AgentControlAdapterInfo {
  id: string;
  provider: string;
  priority: number;
  canSwitchEffort: boolean;
  effortOptions?: string[];
}

export interface AgentControlAdaptersList {
  adapters: AgentControlAdapterInfo[];
}

export interface AgentControlChangedEvent {
  adapters: number;
}

export interface AgentsControlV1Methods {
  capabilities(params: AgentControlCapabilitiesParams): AgentControlCapabilities;
  sendPrompt(params: AgentSendPromptParams): AgentSendPromptResult;
  interrupt(params: AgentControlCapabilitiesParams): AgentInterruptResult;
  slashCommands(params: AgentControlCapabilitiesParams): AgentSlashCommandsResult;
  listAdapters(): AgentControlAdaptersList;
}

export interface AgentsControlV1Events {
  changed: AgentControlChangedEvent;
}

/**
 * Three-tier AI agent session control router (L1 silent terminal/CLI injection,
 * L2 registered native GUI adapters via the `agents.controls` extension seam,
 * and L3 view-only fallback). Approvals reuse `approvals/v1`.
 *
 * @since 0.3.17-beta.2
 */
export declare const agentsControlV1: ServiceDefinition<AgentsControlV1Methods, AgentsControlV1Events, {}>;
