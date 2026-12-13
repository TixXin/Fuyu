import type { LocalizedText } from "./manifest.mjs";

export type ExtensionSchemaType = "object" | "array" | "string" | "number" | "integer" | "boolean" | "null";

export interface ExtensionPointSchema {
  type?: ExtensionSchemaType | ExtensionSchemaType[];
  description?: string;
  const?: unknown;
  enum?: unknown[];
  minLength?: number;
  maxLength?: number;
  minimum?: number;
  maximum?: number;
  minItems?: number;
  maxItems?: number;
  required?: string[];
  properties?: Record<string, ExtensionPointSchema>;
  items?: ExtensionPointSchema;
  additionalProperties?: boolean | ExtensionPointSchema;
}

export interface PluginExtensionPoint {
  /** Human-readable description of what contributors provide for this extension point. */
  description?: string | LocalizedText;
  /** Optional lightweight JSON Schema subset used to validate declarative and runtime contribution payloads. */
  schema?: ExtensionPointSchema;
  /** Whether multiple contributions are active together (default `true`). */
  multiple?: boolean;
}

export interface ExtensionSchemaValidationError {
  path: string;
  message: string;
}

export interface ExtensionSchemaValidationResult {
  ok: boolean;
  errors: ExtensionSchemaValidationError[];
}

export declare const MAX_EXTENSION_POINTS: number;
export declare const MAX_CONTRIBUTE_POINTS: number;
export declare const MAX_CONTRIBUTIONS_PER_POINT: number;
export declare const MAX_CONTRIBUTES_BYTES: number;
export declare const MAX_EXTENSION_SCHEMA_DEPTH: number;
export declare const MAX_EXTENSION_SCHEMA_BYTES: number;
export declare const MAX_EXTENSION_SCHEMA_PROPERTIES: number;
export declare const MAX_EXTENSION_SCHEMA_ENUM: number;
export declare const MAX_CONTRIBUTES_DEPTH: number;
export declare const CONTRIBUTION_ID: RegExp;
export declare const EXTENSION_SCHEMA_TYPES: readonly ExtensionSchemaType[];
export declare const EXTENSION_SCHEMA_FIELDS: readonly string[];

export declare function isJsonValue(value: unknown, depth?: number, maxDepth?: number): boolean;
export declare function validateExtensionSchema(schema: unknown, path?: string): { ok: boolean; errors: Array<{ path: string; code: string; message: string }> };
export declare function validateExtensionValue(schema: ExtensionPointSchema | null | undefined, value: unknown, path?: string): ExtensionSchemaValidationResult;
export declare function extensionPointsOf(app: unknown): Record<string, PluginExtensionPoint>;
export declare function contributesOf(app: unknown): Record<string, unknown[]>;
