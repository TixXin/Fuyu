export type ActivationCondition =
  | { kind: "startup" }
  | { kind: "service"; service: string }
  | { kind: "command"; command: string }
  | { kind: "window"; window: string }
  | { kind: "schedule"; minutes: number };

export declare const ACTIVATION_KINDS: readonly ["startup", "service", "command", "window", "schedule"];
export declare const SCHEDULE_LIMIT_MINUTES: number;
export declare function parseActivation(text: unknown): ActivationCondition | null;
export declare function activationOf(app: { activation?: unknown } | null | undefined): Exclude<ActivationCondition, { kind: "startup" }>[] | null;
