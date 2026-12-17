import type { AgentControlAdapterInfo } from "@fuyu/plugin-services";

export interface ControlSessionContext {
  provider: string;
  sessionId: string;
  cwd: string | null;
  title: string | null;
  hostApp: string | null;
  running: boolean;
  desktopApp?: string | null;
  screenLocked?: boolean;
  reasonCode?: string;
}

export interface ControlAdapterMatch {
  matched: boolean;
  canSwitchEffort?: boolean;
  effortOptions?: string[];
  needsUnlock?: boolean;
  bringsToFront?: boolean;
  reasonCode?: string;
}

export interface ControlAdapterSendParams extends ControlSessionContext {
  text: string;
  effort: string | null;
  model: string | null;
  allowForegroundFallback: boolean;
  steer?: boolean;
}

export interface ControlAdapterSendOutcome {
  accepted: boolean;
  mode?: string;
  errorCode?: string;
  message?: string;
}

export interface ControlAdapterSpec {
  id?: string;
  provider: string;
  priority?: number;
  match?: (session: ControlSessionContext) => boolean | ControlAdapterMatch | Promise<boolean | ControlAdapterMatch>;
  sendPrompt: (params: ControlAdapterSendParams) => ControlAdapterSendOutcome | Promise<ControlAdapterSendOutcome>;
  switchEffort?: (params: ControlSessionContext & { effort: string }) => boolean | { ok: boolean; errorCode?: string; message?: string } | Promise<boolean | { ok: boolean; errorCode?: string; message?: string }>;
  effortOptions?: string[];
  needsUnlock?: boolean;
}

export interface ControlAdapterRegistry {
  register(spec: ControlAdapterSpec): () => void;
  list(): AgentControlAdapterInfo[];
  matchAdapter(session: ControlSessionContext): Promise<{
    adapter: ControlAdapterSpec & { id: string; priority: number; needsUnlock: boolean };
    canSwitchEffort: boolean;
    effortOptions?: string[];
    needsUnlock: boolean;
  } | null>;
  subscribe(listener: (adapters: number) => void): () => void;
  clear(): void;
}

export declare function normalizeCapabilitiesParams(params: unknown): { provider: string; sessionId: string };
export declare function normalizeSendPromptParams(params: unknown): {
  provider: string;
  sessionId: string;
  text: string;
  effort: string | null;
  model: string | null;
  allowForegroundFallback: boolean;
  steer: boolean;
};
export declare function createControlAdapterRegistry(): ControlAdapterRegistry;
export declare function provideControlService(ctx: unknown, registry?: ControlAdapterRegistry): unknown;
