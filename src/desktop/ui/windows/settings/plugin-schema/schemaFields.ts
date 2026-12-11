import type { PluginConfigValues } from "@fuyu/plugin-services";

export type SchemaJson = PluginConfigValues[string];
export type SchemaText = string | Record<string, string>;

export type SchemaField = {
  type?: string;
  title?: SchemaText;
  description?: SchemaText;
  default?: SchemaJson;
  enum?: Array<string | number>;
  enumTitles?: Record<string, SchemaText>;
  minimum?: number;
  maximum?: number;
  format?: string;
  items?: SchemaField;
  minItems?: number;
  maxItems?: number;
  properties?: Record<string, SchemaField>;
  when?: Record<string, SchemaJson>;
};

export type FieldKind = "boolean" | "select" | "choices" | "number" | "text" | "multiline" | "secret" | "file" | "folder" | "list" | "object";

const isRecord = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === "object" && !Array.isArray(value);

export function resolveSchemaText(value: SchemaText | undefined, locale: string, fallback: string): string {
  if (isRecord(value)) return value[locale] ?? value.en ?? value["zh-CN"] ?? fallback;
  return typeof value === "string" ? value : fallback;
}

export function fieldKind(field: SchemaField): FieldKind {
  if (field.type === "boolean") return "boolean";
  if (field.type === "array") return Array.isArray(field.items?.enum) ? "choices" : "list";
  if (field.type === "object") return "object";
  if (Array.isArray(field.enum)) return "select";
  if (field.type === "number" || field.type === "integer") return "number";
  if (field.format === "secret") return "secret";
  if (field.format === "file") return "file";
  if (field.format === "folder") return "folder";
  if (field.format === "multiline") return "multiline";
  return "text";
}

export const isBlockKind = (kind: FieldKind) => kind === "choices" || kind === "list" || kind === "object" || kind === "multiline";

export function enumLabel(field: SchemaField, value: string | number, locale: string): string {
  return resolveSchemaText(field.enumTitles?.[String(value)], locale, String(value));
}

const sameJson = (left: unknown, right: unknown) => JSON.stringify(left) === JSON.stringify(right);

export function isFieldVisible(field: SchemaField, values: PluginConfigValues): boolean {
  if (!isRecord(field.when)) return true;
  return Object.entries(field.when).every(([key, expected]) => {
    const actual = values[key];
    return Array.isArray(expected) ? expected.some((option) => sameJson(option, actual)) : sameJson(expected, actual);
  });
}

export function draftOf(value: unknown): string {
  return value === undefined || value === null ? "" : String(value);
}

export function parseNumberDraft(raw: string): number | null {
  const text = raw.trim();
  if (text === "") return null;
  const parsed = Number(text);
  return Number.isFinite(parsed) ? parsed : null;
}

export function toggleChoice(current: unknown, option: string | number, on: boolean, options: ReadonlyArray<string | number>): Array<string | number> {
  const chosen = new Set(Array.isArray(current) ? current : []);
  if (on) chosen.add(option);
  else chosen.delete(option);
  return options.filter((item) => chosen.has(item));
}

export function blankValue(field: SchemaField | undefined): SchemaJson {
  if (!field) return "";
  if (field.default !== undefined) return structuredClone(field.default);
  if (field.type === "boolean") return false;
  if (field.type === "number" || field.type === "integer") return typeof field.minimum === "number" ? field.minimum : 0;
  if (Array.isArray(field.enum) && field.enum.length > 0) return field.enum[0];
  if (field.type === "object") {
    const out: Record<string, SchemaJson> = {};
    for (const [key, sub] of Object.entries(field.properties ?? {})) out[key] = blankValue(sub);
    return out;
  }
  if (field.type === "array") return [];
  return "";
}

export function listOf(value: unknown): SchemaJson[] {
  return Array.isArray(value) ? (value as SchemaJson[]) : [];
}

export function objectOf(value: unknown): Record<string, SchemaJson> {
  return isRecord(value) ? (value as Record<string, SchemaJson>) : {};
}

export function canAddItem(field: SchemaField, length: number): boolean {
  return typeof field.maxItems !== "number" || length < field.maxItems;
}

export function canRemoveItem(field: SchemaField, length: number): boolean {
  return typeof field.minItems !== "number" || length > field.minItems;
}
