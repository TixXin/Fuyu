import type {
  DefinedSlotHandle,
  DefinedSlotRenderOptions,
  PublicSlotContribution,
  SlotAcceptMode,
  SlotBoundaryFailure,
  SlotRule,
} from "../slot-props.mjs";

export type {
  DefinedSlotHandle,
  DefinedSlotRenderOptions,
  PublicSlotContribution,
  SlotAcceptMode,
  SlotBoundaryFailure,
  SlotRule,
};

export interface SlotItemInput {
  id: string;
  order?: number;
  component?: unknown;
  view?: Readonly<Record<string, unknown>>;
  [key: string]: unknown;
}

export interface SlotItem extends SlotItemInput {
  order: number;
  owner: string;
  seq: number;
  external: boolean;
  replaces: string[];
  permissions: readonly string[];
}

export interface SlotRejectInfo {
  readonly slot: string;
  readonly id: string;
  readonly dropped: boolean;
}

export interface SlotAddOptions {
  external?: boolean;
  experimental?: readonly string[];
  permissions?: readonly string[];
  onReject?: (error: SlotError, info: SlotRejectInfo) => void;
}

export interface SlotRegistry {
  define(name: string, rule?: SlotRule): () => void;
  undefine(name: string, owner?: string): boolean;
  add(name: string, item: SlotItemInput, owner?: string, options?: SlotAddOptions): () => void;
  items(name: string, group?: string): SlotItem[];
  setDisabledOwners(owners: Iterable<string>): void;
  disabledOwners(): string[];
  names(surface?: string): string[];
  rule(name: string): (Required<Pick<SlotRule, "kind" | "max" | "perPlugin">> & SlotRule) | undefined;
  subscribe(listener: (name: string) => void): () => void;
}

export type SlotErrorCode = "no-slot" | "bad-name" | "bad-rule" | "bad-item" | "too-many" | "forbidden" | "already-defined";

export declare class SlotError extends Error {
  constructor(code: SlotErrorCode, message: string);
  code: SlotErrorCode;
}

export interface SlotWarnInfo {
  readonly code: string;
  readonly slot: string;
  readonly owner?: string;
  readonly id?: string;
  readonly error?: unknown;
  readonly dropped?: boolean;
  readonly message: string;
}

export interface CreateSlotsOptions {
  maxWaitingPerPluginSlot?: number;
  maxWaitingPerPlugin?: number;
  maxWaitingSlotsPerPlugin?: number;
  maxWaitingTotal?: number;
  maxWaitingShare?: number;
  onWarn?: (info: SlotWarnInfo) => void;
}

export declare const BUILTIN: "builtin";
export declare const MAX_WAITING_PER_PLUGIN_SLOT: number;
export declare const MAX_WAITING_PER_PLUGIN: number;
export declare const MAX_WAITING_SLOTS_PER_PLUGIN: number;
export declare const MAX_WAITING_TOTAL: number;
export declare const MAX_WAITING_SHARE: number;

export function slotWindow(name: string): string | null;

export function sanitizeSlotProps(source: unknown, allowlist?: readonly string[] | null): Record<string, unknown>;

export function createSlots(definitions?: Record<string, SlotRule>, options?: CreateSlotsOptions): SlotRegistry;
