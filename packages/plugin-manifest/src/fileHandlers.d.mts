export type FileHandler = {
  id: string;
  title: Record<string, string>;
  command: string;
  extensions: string[];
  multiple: boolean;
};

export type FileHandlerSource = "drop" | "open-with" | "context-menu";

export declare const MAX_FILE_HANDLERS: number;
export declare const MAX_FILE_HANDLER_EXTENSIONS: number;
export declare const MAX_HANDLED_FILES: number;
export declare const FILE_HANDLER_SOURCES: readonly ["drop", "open-with", "context-menu"];
export declare const FILE_HANDLER_ID: RegExp;
export declare const FILE_HANDLER_EXTENSION: RegExp;
export declare const DANGEROUS_FILE_EXTENSIONS: readonly string[];
export declare function isDangerousExtension(extension: unknown): boolean;
export declare function fileHandlersOf(app: unknown): FileHandler[];
