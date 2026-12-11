import type { ServiceDefinition } from "../define.mjs";

import type { SelectionSource } from "../generated/rust.mjs";

export type SelectionPermissionStatus = {
  declared: boolean;
  granted: boolean;
  osReady: boolean;
};

export type SelectionGetParams = {
  fallback?: boolean;
};

export type SelectionResult = {
  text: string | null;
  truncated: boolean;
  source: SelectionSource | null;
  app: string | null;
  at: number;
};

export type SelectionMethods = {
  permissions(): SelectionPermissionStatus;
  get(params?: SelectionGetParams): SelectionResult;
};

export type SelectionEvents = {};

export declare const SELECTION_SOURCES: readonly SelectionSource[];
export declare const SELECTION_MAX_LENGTH: number;

/** @since 0.3.17-beta.6 */
export const selectionV1: ServiceDefinition<SelectionMethods, SelectionEvents, {}>;
