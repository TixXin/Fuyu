import type { ServiceDefinition } from "../define.mjs";
import type { DragStartResult } from "../generated/rust.mjs";

export type { DragStartResult } from "../generated/rust.mjs";

export declare const DRAG_MAX_PATHS: 20;

export type DragPermissionStatus = {
  declared: boolean;
  granted: boolean;
};

export type DragMethods = {
  /** Check whether `"drag:files"` is declared and granted by the user in plugin details. */
  permissions(): DragPermissionStatus;
  /** Start a native OS file drag-out for 1-20 existing local paths. Requires `"drag:files"` declaration and user grant; refused for restricted plugins. */
  start(params: { paths: string[] }): DragStartResult;
};

export type DragEvents = Record<never, never>;

/** @since 0.3.18-beta.1 */
export const dragV1: ServiceDefinition<DragMethods, DragEvents, {}>;
