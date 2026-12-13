type Localized = { readonly "zh-CN": string; readonly en: string };
type LocalText = string | Localized | { readonly "zh-CN": string } | { readonly en: string };
type Json = null | boolean | number | string | readonly Json[] | { readonly [key: string]: Json };

export type ActionKind = "market" | "local";
export type RiskLevel = "none" | "low" | "medium" | "high";
export type ActionInput = "none" | "text" | "url" | "file" | "files" | "image" | "json";
export type BranchConditionKey = "contains" | "equals" | "matches" | "kind" | "exists" | "notEmpty";
export type ActionSurface = "clipboard" | "selection" | "search" | "island" | "hotkey";
export type ActionMatch = "url" | "email" | "number" | "path" | "json" | "timestamp" | { readonly regex: string };
export type TemplateFilter = "url" | "json" | "trim" | "lower" | "upper" | "first-line" | "truncate";
export type TemplateVariable = "input" | "prev" | "now" | "today" | "params" | "steps" | "secret";
export type TransformOp =
  | "trim"
  | "upper"
  | "lower"
  | "url-encode"
  | "url-decode"
  | "base64-encode"
  | "base64-decode"
  | "json-format"
  | "template"
  | "replace"
  | "extract"
  | "json-get"
  | "timestamp-to-date"
  | "date-to-timestamp";
export type HttpMethod = "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD";
export type AiTask = "summarize" | "polish" | "grammar" | "translate";
export type ShowAction = "copy" | "paste" | "todo";

export type ActionParam = {
  readonly id: string;
  readonly label: LocalText;
  readonly type: "text" | "number" | "select" | "boolean";
  readonly options?: readonly string[];
  readonly default?: string | number | boolean;
  readonly remember?: boolean;
};

type StepBase = { readonly id?: string };
export type TransformStep = StepBase & {
  readonly type: "transform";
  readonly op: TransformOp;
  readonly text: string;
  readonly pattern?: string;
  readonly replacement?: string;
  readonly ignoreCase?: boolean;
  readonly group?: number;
  readonly path?: string;
  readonly unit?: "auto" | "s" | "ms";
};
export type ShowStep = StepBase & { readonly type: "show"; readonly text: string | Localized; readonly actions?: readonly ShowAction[] };
export type CopyStep = StepBase & { readonly type: "copy"; readonly text: string };
export type PasteStep = StepBase & { readonly type: "paste"; readonly text: string; readonly enter?: boolean };
export type OpenUrlStep = StepBase & { readonly type: "openUrl"; readonly url: string };
export type TodoStep = StepBase & { readonly type: "todo"; readonly title: string; readonly date?: string; readonly project?: string; readonly note?: string };
export type NoteStep = StepBase & { readonly type: "note"; readonly append: string };
export type HttpStep = StepBase & {
  readonly type: "http";
  readonly method: HttpMethod;
  readonly url: string;
  readonly headers?: Readonly<Record<string, string>>;
  readonly body?: string;
  readonly json?: Json;
  readonly pick?: string;
  readonly timeoutMs?: number;
};
export type AiStep = StepBase & { readonly type: "ai"; readonly text: string } & ({ readonly task: AiTask; readonly prompt?: never } | { readonly prompt: string; readonly task?: never });
export type CommandStep = StepBase & { readonly type: "command"; readonly plugin: string; readonly command: string; readonly args?: Json; readonly inputFrom?: string };
export type RunStep = StepBase & {
  readonly type: "run";
  readonly program: string;
  readonly args: readonly string[];
  readonly cwd?: string;
  readonly stdin?: string;
  readonly timeoutMs?: number;
};
export type BranchWhen = {
  readonly from?: string;
  readonly contains?: string;
  readonly equals?: string | number | boolean | null;
  readonly matches?: string;
  readonly kind?: string;
  readonly exists?: boolean;
  readonly notEmpty?: boolean;
};
export type BranchStep = StepBase & {
  readonly type: "branch";
  readonly when: BranchWhen;
  readonly then: readonly ActionStep[];
  readonly else?: readonly ActionStep[];
};
export type ServiceStep = StepBase & {
  readonly type: "service";
  readonly service: string;
  readonly method: string;
  readonly params?: Json;
  readonly inputFrom?: string;
  readonly pick?: string;
  readonly timeoutMs?: number;
};
export type IntentStep = StepBase & {
  readonly type: "intent";
  readonly payloadType?: string;
  readonly plugin?: string;
  readonly command?: string;
  readonly inputFrom?: string;
  readonly text?: string;
  readonly url?: string;
  readonly path?: string;
  readonly paths?: readonly string[];
  readonly data?: Json;
};
export type ActionStep = TransformStep | ShowStep | CopyStep | PasteStep | OpenUrlStep | TodoStep | NoteStep | HttpStep | AiStep | CommandStep | RunStep | BranchStep | ServiceStep | IntentStep;
export type StepType = ActionStep["type"];

export type ActionDocument = {
  readonly format: 1 | 2;
  readonly id: string;
  readonly version?: string;
  readonly title: LocalText;
  readonly description?: LocalText;
  readonly icon?: string;
  readonly keywords?: readonly string[];
  readonly keyword?: string;
  readonly engines?: { readonly fuyu: string };
  readonly platforms?: readonly ("windows" | "macos")[];
  readonly accepts?: { readonly input: ActionInput; readonly match?: ActionMatch; readonly minLength?: number; readonly maxLength?: number };
  readonly params?: readonly ActionParam[];
  readonly surfaces?: readonly ActionSurface[];
  readonly keybinding?: string;
  readonly steps: readonly ActionStep[];
};

export type ActionProblem = { readonly path: string; readonly message: string };
export type ActionCommand = { readonly program: string; readonly args: readonly string[]; readonly cwd?: string; readonly line: string };
export type ActionSummary = {
  readonly id: string;
  readonly kind: ActionKind;
  readonly risk: RiskLevel;
  readonly input: ActionInput;
  readonly surfaces: readonly ActionSurface[];
  readonly domains: readonly string[];
  readonly plugins: readonly string[];
  readonly services?: readonly string[];
  readonly ai: boolean;
  readonly commands: readonly ActionCommand[];
  readonly secrets: readonly string[];
  readonly sentences: readonly Localized[];
};
export type ActionCheck =
  | { readonly ok: true; readonly kind: ActionKind; readonly errors: readonly []; readonly warnings: readonly ActionProblem[]; readonly summary: ActionSummary }
  | { readonly ok: false; readonly kind: ActionKind | null; readonly errors: readonly ActionProblem[]; readonly warnings: readonly ActionProblem[]; readonly summary: null };
export type ActionCheckOptions = { readonly kind?: ActionKind };

export type TemplateRef = { readonly kind: "input" | "prev" | "now" | "today" } | { readonly kind: "params" | "steps" | "secret"; readonly name: string };
export type TemplatePart =
  | string
  | { readonly ref: TemplateRef; readonly filters: readonly ({ readonly name: Exclude<TemplateFilter, "truncate"> } | { readonly name: "truncate"; readonly n: number })[]; readonly source: string; readonly offset: number };
export type TemplateValues = {
  readonly input?: string;
  readonly prev?: unknown;
  readonly now?: string;
  readonly today?: string;
  readonly params?: Readonly<Record<string, unknown>>;
  readonly steps?: Readonly<Record<string, unknown>>;
  readonly secret?: Readonly<Record<string, string>>;
};
export type UrlTarget = { readonly scheme: string; readonly host: string | null; readonly error?: never } | { readonly error: string; readonly scheme?: never; readonly host?: never };

export declare const ACTION_FORMAT: 1;
export declare const ACTION_FORMAT_V2: 2;
export declare const ACTION_FORMATS: readonly (1 | 2)[];
export declare const ACTION_SUFFIX: ".fuyu-action.json";
export declare const MAX_ACTION_BYTES: number;
export declare const MAX_STEPS: number;
export declare const MAX_PARAMS: number;
export declare const MAX_ACTION_KEYWORDS: number;
export declare const MAX_REGEX: number;
export declare const MAX_HTTP_TIMEOUT_MS: number;
export declare const MAX_RUN_TIMEOUT_MS: number;
export declare const MAX_BRANCH_DEPTH: number;
export declare const MAX_INTENT_PATHS: number;
export declare const TYPED_VALUE_TAG: "__fuyuTypedValue";
export declare const V1_INPUTS: readonly ("none" | "text")[];
export declare const INPUTS: readonly ActionInput[];
export declare const BRANCH_CONDITIONS: readonly BranchConditionKey[];
export declare const HIGH_RISK_SERVICES: readonly string[];
export declare const MATCHES: readonly Exclude<ActionMatch, object>[];
export declare const SURFACES: readonly ActionSurface[];
export declare const PARAM_TYPES: readonly ActionParam["type"][];
export declare const STEP_TYPES: readonly StepType[];
export declare const TRANSFORM_OPS: readonly TransformOp[];
export declare const HTTP_METHODS: readonly HttpMethod[];
export declare const AI_TASKS: readonly AiTask[];
export declare const SHOW_ACTIONS: readonly ShowAction[];
export declare const FILTERS: readonly TemplateFilter[];
export declare const VARIABLES: readonly TemplateVariable[];
export declare const WEB_SCHEMES: readonly string[];
export declare const OPEN_SCHEMES: readonly string[];
export declare const RISK_LEVELS: readonly RiskLevel[];
export declare const STEP_RISKS: Readonly<Record<StepType, RiskLevel>>;

export declare function checkAction(doc: unknown, options?: ActionCheckOptions): ActionCheck;
export declare function checkActionText(text: unknown, options?: ActionCheckOptions): ActionCheck;
export declare function summarizeAction(doc: ActionDocument): ActionSummary;
export declare function actionKind(id: unknown): ActionKind | null;
export declare function surfacesOf(doc: Pick<ActionDocument, "accepts" | "surfaces">): ActionSurface[];
export declare function commandLine(program: string, args: readonly string[]): string;
export declare function parseTemplate(text: unknown): { parts: TemplatePart[]; errors: string[] };
export declare function templateRefs(text: unknown): TemplateRef[];
export declare function renderTemplate(text: string, values: TemplateValues): string;
export declare function renderValue<T extends Json>(value: T, values: TemplateValues): T;
export declare function urlTarget(text: unknown, schemes?: readonly string[]): UrlTarget;

export type ReviewTier = "green" | "yellow" | "red";
export type ReviewReasonCode = "invalid" | "not-canonical" | "id-mismatch" | "not-newer" | "previous-unreadable" | "run" | "high" | "medium" | "first" | "new-domains" | "new-plugins" | "new-secrets" | "new-ai";
export type ReviewReason = { readonly code: ReviewReasonCode; readonly tier: Exclude<ReviewTier, "green">; readonly "zh-CN": string; readonly en: string };
export type ActionReview = {
  readonly tier: ReviewTier;
  readonly reasons: readonly ReviewReason[];
  readonly check: ActionCheck;
  readonly summary: ActionSummary | null;
  readonly doc: ActionDocument | null;
};
export declare const REVIEW_TIERS: readonly ReviewTier[];
export declare function canonicalActionText(doc: unknown): string;
export declare function actionIdOfPath(path: unknown): string | null;
export declare function actionPathOf(github: string, id: string): string;
export declare function reviewActionText(text: string, options?: { previousText?: string | null; expectedId?: string | null }): ActionReview;
