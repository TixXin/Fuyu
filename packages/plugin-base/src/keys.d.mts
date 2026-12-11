export type KeyBindingErrorCode = "bad-combo" | "reserved" | "bad-options";

export declare class KeyBindingError extends Error {
  constructor(code: KeyBindingErrorCode, message: string);
  readonly code: KeyBindingErrorCode;
}

export interface ParsedKeyCombo {
  key: string;
  mod: boolean;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  meta: boolean;
}

export declare const RESERVED_KEYS: readonly string[];
export function parseKeyCombo(combo: unknown): ParsedKeyCombo | null;
export function isReservedCombo(parsed: ParsedKeyCombo): boolean;
