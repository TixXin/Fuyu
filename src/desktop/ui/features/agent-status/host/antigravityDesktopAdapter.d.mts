import type { BuiltinControlAdapter } from "./claudeDesktopAdapter.d.mts";

export declare const ANTIGRAVITY_DESKTOP_ADAPTER_ID: "fuyu.antigravity-desktop";

export declare function createAntigravityDesktopAdapter(
  callRust: (method: string, params: unknown) => Promise<unknown>,
): BuiltinControlAdapter;
