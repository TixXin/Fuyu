export type CronFields = {
  minute: number[];
  hour: number[];
  day: number[];
  month: number[];
  weekday: number[];
};

export type ActivationCondition =
  | { kind: "startup" }
  | { kind: "service"; service: string }
  | { kind: "command"; command: string }
  | { kind: "window"; window: string }
  | { kind: "schedule"; minutes: number }
  | { kind: "event"; service: string; event: string }
  | { kind: "uri"; path: string }
  | { kind: "cron"; cron: string; fields: CronFields }
  | { kind: "extends"; service: string };

export declare const ACTIVATION_KINDS: readonly ["startup", "service", "command", "window", "schedule", "event", "uri", "cron", "extends"];
export declare const SCHEDULE_LIMIT_MINUTES: number;
export declare function parseActivation(text: unknown): ActivationCondition | null;
export declare function parseCron(text: unknown): CronFields | null;
export declare function cronMatches(fields: CronFields, date: Date): boolean;
export declare function activationOf(app: { activation?: unknown } | null | undefined): Exclude<ActivationCondition, { kind: "startup" }>[] | null;
export declare const IDLE_UNLOAD_MINUTES: Readonly<{ min: number; max: number }>;
export declare function parseIdleUnload(text: unknown): number | null;
export declare function idleUnloadOf(app: { activation?: unknown; idleUnload?: unknown } | null | undefined): number | null;
