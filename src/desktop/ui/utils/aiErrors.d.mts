export type RustErrorShape = {
  code?: unknown;
  message?: unknown;
  data?: { args?: Record<string, unknown>; detail?: string };
};

export function serviceCode(reason: unknown): string;
export function fromRust(error: RustErrorShape): Error & { code: string; data?: { reason: string; args?: Record<string, unknown>; detail?: string } };
export function unwrapTranslatorError(error: unknown): unknown;
