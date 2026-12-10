import type { DraftStep, VariableChoice } from "./draft.ts";

export type StepKit = {
  step: DraftStep;
  index: number;
  readOnly: boolean;
  variables: readonly VariableChoice[];
  idFor: (field: string) => string;
  invalid: (field: string) => boolean;
  text: (field: string) => string;
  set: (field: string, value: unknown) => void;
  tokenOf: (choice: VariableChoice, encode: boolean) => string;
};

export function stringField(step: DraftStep, field: string): string {
  const value = step[field];
  if (typeof value === "string") return value;
  if (typeof value === "number") return String(value);
  return "";
}

export function headersToText(value: unknown): string {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return "";
  return Object.entries(value)
    .map(([name, item]) => `${name}: ${typeof item === "string" ? item : JSON.stringify(item)}`)
    .join("\n");
}

export function textToHeaders(text: string): Record<string, string> | undefined {
  const headers: Record<string, string> = {};
  for (const line of text.split(/\r?\n/)) {
    const at = line.indexOf(":");
    if (at <= 0) continue;
    const name = line.slice(0, at).trim();
    if (name) headers[name] = line.slice(at + 1).trim();
  }
  return Object.keys(headers).length > 0 ? headers : undefined;
}

export function argsToText(value: unknown): string {
  return Array.isArray(value) ? value.map((item) => (typeof item === "string" ? item : JSON.stringify(item))).join("\n") : "";
}

export function textToArgs(text: string): string[] {
  return text === "" ? [] : text.split(/\r?\n/);
}

export function numberOrUndefined(text: string): number | undefined {
  if (text.trim() === "") return undefined;
  const value = Number(text);
  return Number.isFinite(value) ? value : undefined;
}
