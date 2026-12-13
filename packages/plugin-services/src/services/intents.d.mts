import type { Json, ServiceDefinition } from "../define.mjs";

/** Built-in kernel semantic payload base types. */
export type SemanticPayloadBaseType = "text/plain" | "text/markdown" | "url" | "file" | "files" | "image" | "json";

/** A semantic payload type, including optional `json/<schema>` subtypes. */
export type SemanticPayloadType = SemanticPayloadBaseType | `json/${string}`;

export declare const SEMANTIC_PAYLOAD_TYPES: readonly SemanticPayloadBaseType[];
export declare const INTENTS_MAX_INLINE_BYTES: number;
export declare const INTENTS_MAX_PATHS: number;

/** Read-only single-use grant metadata attached when local paths are passed across plugins. */
export interface IntentPathGrant {
  readonly access: "read-only";
  readonly singleUse: true;
}

/** Standard semantic payload passed across plugins via `intents/v1`. */
export interface TypedPayload {
  type: SemanticPayloadType;
  text?: string;
  url?: string;
  path?: string;
  paths?: string[];
  mime?: string;
  data?: Json;
  meta?: Json;
  grant?: IntentPathGrant;
}

export interface IntentTarget {
  plugin: string;
  pluginName: Record<string, string> | null;
  command: string;
  title: Record<string, string>;
  mode: "run" | "view";
  accepts: SemanticPayloadType[];
  produces: SemanticPayloadType[];
  icon?: string;
  dormant?: boolean;
}

export interface IntentFindParams {
  /** One or more offered semantic payload types to match against commands' `accepts`. Omit to list all intent-capable commands. */
  accepts?: SemanticPayloadType | readonly SemanticPayloadType[];
  /** Optional text query filtering plugin/command titles, ids, and keywords. */
  query?: string;
  /** Optional plugin id to omit from the result (for example, the caller itself). */
  excludePlugin?: string;
}

export interface IntentFindResult {
  targets: IntentTarget[];
}

export interface IntentDispatchParams {
  plugin: string;
  command: string;
  payload: TypedPayload;
  confirm?: boolean;
}

export interface IntentDispatchOpen {
  plugin: string;
  command: string;
  args: { payload: TypedPayload };
}

export interface IntentDispatchResult {
  ok: true;
  mode: "run" | "view";
  output: unknown;
  open?: IntentDispatchOpen;
}

export interface IntentsTypesResult {
  types: SemanticPayloadBaseType[];
  maxInlineBytes: number;
  maxPaths: number;
}

export type IntentsMethods = {
  /** Finds enabled commands (including dormant plugins) whose manifest `accepts` matches the offered payload type(s). */
  find(params?: IntentFindParams): IntentFindResult;
  /** Dispatches a validated `TypedPayload` to a compatible target plugin command, waking dormant plugins on demand. */
  dispatch(params: IntentDispatchParams): Promise<IntentDispatchResult> | IntentDispatchResult;
  /** Returns the kernel's supported semantic payload base types and payload limits. */
  types(): IntentsTypesResult;
};

export type IntentsEvents = {
  changed: IntentFindResult;
};

/** @since 0.3.17-beta.6 */
export declare const intentsV1: ServiceDefinition<IntentsMethods, IntentsEvents, Record<never, never>>;
