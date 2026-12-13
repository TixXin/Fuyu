import type { VIEW_LIMITS } from "./protocol.mjs";

export interface ViewValidationError {
  readonly path: string;
  readonly code: string;
  readonly message: string;
}

export interface ViewValidationStats {
  readonly bytes: number;
  readonly nodes: number;
  readonly maxDepth: number;
}

export interface ViewValidationResult {
  readonly ok: boolean;
  readonly errors: readonly ViewValidationError[];
  readonly stats: ViewValidationStats;
}

export interface ValidateViewOptions {
  readonly limits?: Partial<typeof VIEW_LIMITS>;
}

/** Validates a standalone `ViewBlock` against protocol schema, depth, node, size and URL safety rules. */
export declare function validateViewBlock(block: unknown, options?: ValidateViewOptions): ViewValidationResult;

/** Validates a complete `fuyu-view/v1` `ViewDocument` and returns structured errors and usage stats. */
export declare function validateViewDocument(doc: unknown, options?: ValidateViewOptions): ViewValidationResult;
