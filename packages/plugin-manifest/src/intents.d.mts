/** Built-in kernel semantic payload base types. */
export type SemanticPayloadBaseType = "text/plain" | "text/markdown" | "url" | "file" | "files" | "image" | "json";

/** A semantic payload type, including optional `json/<schema>` subtypes. */
export type SemanticPayloadType = SemanticPayloadBaseType | `json/${string}`;

export declare const SEMANTIC_PAYLOAD_TYPES: readonly SemanticPayloadBaseType[];
export declare const MAX_COMMAND_PAYLOAD_TYPES: 8;
export declare const JSON_SUBTYPE_PATTERN: RegExp;
export declare const SEMANTIC_PAYLOAD_PATTERN: string;

export declare function isSemanticPayloadType(value: unknown): value is SemanticPayloadType;
export declare function payloadBaseType(type: unknown): SemanticPayloadBaseType | null;
export declare function semanticPayloadMatches(offered: unknown, accepted: unknown): boolean;
export declare function semanticPayloadCompatible(offered: unknown, acceptedList: unknown): boolean;
