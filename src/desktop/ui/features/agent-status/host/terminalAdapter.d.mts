import type { BuiltinControlAdapter } from "./claudeDesktopAdapter.d.mts";

export declare const TERMINAL_ADAPTER_ID: "fuyu.terminal";

export declare function createTerminalAdapter(callRust: (method: string, params: unknown) => Promise<unknown>): BuiltinControlAdapter;
