import type { ServiceDefinition } from "../define.mjs";

export type ActionSurfaceName = "clipboard" | "selection" | "search" | "island" | "hotkey" | "settings" | "schedule";
export type ActionRiskLevel = "none" | "low" | "medium" | "high";
export type ActionLocalized = { "zh-CN": string; en: string };

/** What the validator in `@fuyu/plugin-market/actions` worked out from the steps (its `summary`). */
export type ActionSummaryInfo = {
  id: string;
  kind: "market" | "local";
  risk: ActionRiskLevel;
  input: "none" | "text";
  surfaces: ActionSurfaceName[];
  domains: string[];
  plugins: string[];
  ai: boolean;
  commands: { program: string; args: string[]; cwd?: string; line: string }[];
  secrets: string[];
  sentences: ActionLocalized[];
};

export type ActionEntry = {
  id: string;
  /** The `.fuyu-action.json` document as stored. */
  doc: Record<string, unknown>;
  summary: ActionSummaryInfo;
  /** `false` when the action's `platforms` leave out this computer; it is then in no entry point. */
  available: boolean;
  /** `false` after `setEnabled({ enabled: false })`: it leaves the clipboard and its shortcut, and only the settings page can still run it. Kept on this computer only. */
  enabled: boolean;
  /** How it came here when it was imported rather than made here or installed from the market: shown as not reviewed. Kept on this computer only. */
  imported: ActionImportSource | null;
  /** Set by the market when this version is on its revocation list: the action is off and cannot be turned on. Kept on this computer only. */
  revoked: ActionRevokedMark | null;
  /** Secret names the steps use that have no value yet. */
  missingSecrets: string[];
  /** The `actions` plugin command that runs it from a shortcut, or `null` when it has no `keybinding` and no `hotkey` surface. */
  command: string | null;
};

export type ActionImportSource = "file" | "link";
export type ActionRevokedMark = { version: string; reason: ActionLocalized };

export type ActionBroken = { file: string; id: string | null; errors: { path: string; message: string }[] };

export type ActionRunState = "running" | "done" | "failed" | "canceled" | "needs-confirm" | "needs-params" | "needs-secrets";

export type ActionShown = { text: ActionLocalized; actions: ("copy" | "paste" | "todo")[] };

export type ActionRunError = {
  /** 1-based step number; 0 when the action failed before any step ran. */
  step: number;
  type: string;
  code: string;
  message: string;
};

export type ActionConfirmInfo = {
  risk: ActionRiskLevel;
  /** Why it asks: the first run, new domains or plugins since the last yes, a `run` step that asks every time, or a plugin having it type into the active window. */
  reason: "first" | "changed" | "command" | "typing";
  /** Fingerprint of the steps, input and parameters shown here; send it back as `content` together with `confirmed`. */
  content: string;
  sentences: ActionLocalized[];
  /** Command lines of the `run` steps with this input filled in. */
  commands: string[];
  /** Text the action will type into the active window, with this input filled in. */
  typed: string[];
  /** The plugin that made this action, or changed what it does (`changed`), since the user last agreed to it; left out for the user's own content. */
  by?: { plugin: string; name: ActionLocalized | null; changed: boolean };
};

export type ActionTraceStep = {
  step: number;
  /** 1-based position in the action's own `steps`; the steps inside a branch have the position of that branch. */
  top: number;
  type: string;
  ok: boolean;
  /** What the step gave the next ones, or `null` for a step without an output. */
  output: string | null;
  ms: number;
};

export type ActionRunResult = {
  runId: string;
  actionId: string;
  state: Exclude<ActionRunState, "running">;
  /** Output of the last step that has one. */
  output: string | null;
  shown: ActionShown[];
  /** Set when an `ai` step ran: whether the model ran on this computer. */
  ai: { local: boolean } | null;
  error: (ActionRunError & { data?: { plugin?: string } }) | null;
  confirm?: ActionConfirmInfo;
  /** Parameters to ask before running (`needs-params`). */
  params?: Record<string, unknown>[];
  /** Secret names without a value (`needs-secrets`). */
  secrets?: string[];
  /** The input, so the island can run the action again after asking (`needs-*` states of text actions). */
  input?: string;
  /** Each step that ran, when the run asked for `trace` (the settings page's trial run). */
  trace?: ActionTraceStep[];
};

export type ActionRunParams = {
  id: string;
  input?: string;
  params?: Record<string, string | number | boolean>;
  surface?: ActionSurfaceName;
  /** Lets the caller cancel the run before it answers; letters, digits, `-` and `_`, at most 64. */
  runId?: string;
  /** The user said yes to the confirmation; `"always"` also ticks "don't ask again" for an action with a `run` step. */
  confirmed?: boolean | "always";
  /** `confirm.content` of the confirmation the user said yes to; without it, or when the action, input or parameters differ from what was shown, it asks again. */
  content?: string;
  /** Also return each step's output in `trace`. */
  trace?: boolean;
};

export type ActionScheduleTrigger =
  | { kind: "once"; runAt: number }
  | { kind: "interval"; everyMinutes: number; anchorAt?: number }
  | { kind: "daily"; hour: number; minute: number; weekdays?: number[] }
  | { kind: "cron"; expr: string };

export type ActionScheduleLastRunState = "done" | "failed" | "canceled" | "blocked";

export type ActionScheduleLastRun = {
  at: number;
  scheduledAt: number | null;
  state: ActionScheduleLastRunState;
  error: string | null;
  /** `error.code` of a run that failed, for example `turned-off`. Missing on older data. */
  code?: string;
  catchUp: boolean;
};

export type ActionScheduleInput = {
  id?: string;
  actionId: string;
  enabled?: boolean;
  trigger: ActionScheduleTrigger;
  catchUpMissed?: boolean;
  notifyOnFailure?: boolean;
  input?: string;
};

export type ActionScheduleEntry = {
  id: string;
  actionId: string;
  enabled: boolean;
  /** Why it is off: `run` when a one-time schedule finished, `user` when it was switched off, `missed` when its one time passed without a run. Missing on older data. */
  offBy?: "run" | "user" | "missed";
  trigger: ActionScheduleTrigger;
  catchUpMissed: boolean;
  notifyOnFailure: boolean;
  input?: string;
  createdAt: number;
  updatedAt: number;
  lastRun: ActionScheduleLastRun | null;
  nextRuns: number[];
  actionAvailable: boolean;
};

export type ActionsMethods = {
  list(): { actions: ActionEntry[]; broken: ActionBroken[] };
  get(params: { id: string }): ActionEntry;
  /** Checks the document with `checkAction` first; a document that fails is refused with code `invalid` and `data.errors`. `from` marks an import from a file or a share link: the entry is then `imported` and earlier confirmations of that id are forgotten. */
  save(params: { doc: Record<string, unknown>; from?: ActionImportSource | "market" }): ActionEntry;
  /** Also forgets the action's secrets, confirmations and remembered parameters. A plugin can remove, and with `save` change, only the actions it made itself; for any other it is refused with `not-owner`. */
  remove(params: { id: string }): { removed: boolean };
  setEnabled(params: { id: string; enabled: boolean }): ActionEntry;
  setRevoked(params: { id: string; revoked: ActionRevokedMark | null }): ActionEntry;
  run(params: ActionRunParams): ActionRunResult;
  cancel(params: { runId: string }): { canceled: boolean };
  secrets(params: { id: string }): { names: string[]; missing: string[] };
  setSecret(params: { id: string; name: string; value: string }): { names: string[]; missing: string[] };
  removeSecret(params: { id: string; name: string }): { names: string[]; missing: string[] };
  listSchedules(): { schedules: ActionScheduleEntry[] };
  saveSchedule(params: { schedule: ActionScheduleInput }): ActionScheduleEntry;
  removeSchedule(params: { id: string }): { removed: boolean };
  runSchedule(params: { id: string }): ActionRunResult;
};

export type ActionRunEvent = {
  runId: string;
  actionId: string;
  surface: ActionSurfaceName;
  state: ActionRunState;
  /** 1-based step that is running, while `state` is `running`. */
  step?: number;
  /** Position of that step in the action's own `steps`, as in `trace`. */
  top?: number;
  result?: ActionRunResult;
  /** Present on `schedule` runs; `false` keeps failure notifications silent on the island. */
  notifyOnFailure?: boolean;
};

export type ActionsEvents = {
  changed: { ids: string[] };
  run: ActionRunEvent;
};

export type ActionsErrorCode = "bad-params" | "not-found" | "invalid" | "busy" | "forbidden" | "not-owner";

/** @since 0.3.15-beta.3 */
export const actionsV1: ServiceDefinition<ActionsMethods, ActionsEvents, {}>;
