import type { ControlAdapterSendOutcome, ControlAdapterSendParams, ControlSessionContext } from "./controlHost.d.mts";

export declare const CLAUDE_DESKTOP_ADAPTER_ID: "fuyu.claude-desktop";

export interface BuiltinControlAdapter {
  id: string;
  provider: string;
  priority: number;
  needsUnlock: boolean;
  switchEffort: null;
  match(session: ControlSessionContext): false | { matched: true; needsUnlock: boolean; bringsToFront: boolean; canSteer?: boolean; reasonCode?: string };
  sendPrompt(params: ControlAdapterSendParams): Promise<ControlAdapterSendOutcome>;
}

export declare function createClaudeDesktopAdapter(callRust: (method: string, params: unknown) => Promise<unknown>): BuiltinControlAdapter;
export declare function matchBuiltinAdapter(
  adapters: readonly BuiltinControlAdapter[],
  session: ControlSessionContext,
): Promise<{ adapter: BuiltinControlAdapter; canSwitchEffort: false; effortOptions: undefined; needsUnlock: boolean; bringsToFront: boolean; canSteer: boolean; reasonCode?: string } | null>;
