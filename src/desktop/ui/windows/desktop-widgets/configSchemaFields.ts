import type { DesktopWidgetMaterial } from "../../features/desktop-widgets/types.ts";

export const ALL_DESKTOP_MATERIALS: readonly DesktopWidgetMaterial[] = [
  "solid",
  "liquid-glass",
  "image",
  "frameless",
];

export const NON_CUSTOM_BACKDROP_MATERIALS: readonly DesktopWidgetMaterial[] = [
  "solid",
  "frameless",
];

export const MAX_CONFIG_SCHEMA_FIELDS = 32;

export function allowedDesktopMaterials(
  allowCustomBackdrop?: boolean,
): readonly DesktopWidgetMaterial[] {
  return allowCustomBackdrop === false ? NON_CUSTOM_BACKDROP_MATERIALS : ALL_DESKTOP_MATERIALS;
}

export function resolveEffectiveDesktopMaterial(input: {
  itemMaterial?: DesktopWidgetMaterial;
  defaultMaterial: DesktopWidgetMaterial;
  chromeLocked?: boolean;
  allowCustomBackdrop?: boolean;
}): DesktopWidgetMaterial {
  if (input.chromeLocked) return "frameless";
  const raw = input.itemMaterial ?? input.defaultMaterial;
  if (input.allowCustomBackdrop === false && (raw === "liquid-glass" || raw === "image")) {
    return input.defaultMaterial === "frameless" ? "frameless" : "solid";
  }
  return raw;
}

export type ConfigSchemaScalarField =
  | {
      key: string;
      label: string;
      description?: string;
      kind: "boolean";
      defaultValue: boolean;
    }
  | {
      key: string;
      label: string;
      description?: string;
      kind: "enum";
      options: readonly unknown[];
      defaultValue: unknown;
    }
  | {
      key: string;
      label: string;
      description?: string;
      kind: "string";
      minLength?: number;
      maxLength?: number;
      pattern?: string;
      format?: string;
      defaultValue: string;
    }
  | {
      key: string;
      label: string;
      description?: string;
      kind: "number" | "integer";
      minimum?: number;
      maximum?: number;
      multipleOf?: number;
      defaultValue?: number;
    };

export type ConfigSchemaArrayField = {
  key: string;
  label: string;
  description?: string;
  kind: "array";
  itemType: "string" | "number" | "integer" | "boolean";
  itemEnum?: readonly unknown[];
  minItems?: number;
  maxItems?: number;
  defaultValue: readonly unknown[];
};

export type ConfigSchemaObjectField = {
  key: string;
  label: string;
  description?: string;
  kind: "object";
  subFields: readonly ConfigSchemaScalarField[];
  defaultValue: Record<string, unknown>;
};

export type ConfigSchemaField =
  | ConfigSchemaScalarField
  | ConfigSchemaArrayField
  | ConfigSchemaObjectField;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function finiteNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function extractScalarField(key: string, prop: Record<string, unknown>): ConfigSchemaScalarField | null {
  if (prop.format === "secret") return null;
  const label = typeof prop.title === "string" && prop.title.trim() ? prop.title.trim() : key;
  const description = typeof prop.description === "string" && prop.description.trim()
    ? prop.description.trim()
    : undefined;

  if (Array.isArray(prop.enum) && prop.enum.length > 0) {
    return {
      key,
      label,
      ...(description ? { description } : {}),
      kind: "enum",
      options: prop.enum,
      defaultValue: prop.default !== undefined ? prop.default : prop.enum[0],
    };
  }

  const rawType = typeof prop.type === "string"
    ? prop.type
    : Array.isArray(prop.type)
      ? prop.type.find((item): item is string => typeof item === "string" && item !== "null")
      : undefined;

  if (rawType === "boolean" || (!rawType && typeof prop.default === "boolean")) {
    return {
      key,
      label,
      ...(description ? { description } : {}),
      kind: "boolean",
      defaultValue: prop.default === true,
    };
  }

  if (rawType === "number" || rawType === "integer" || (!rawType && typeof prop.default === "number")) {
    const kind = rawType === "integer" ? "integer" : "number";
    const minimum = finiteNumber(prop.minimum);
    const maximum = finiteNumber(prop.maximum);
    const multipleOf = finiteNumber(prop.multipleOf);
    const defaultValue = finiteNumber(prop.default);
    return {
      key,
      label,
      ...(description ? { description } : {}),
      kind,
      ...(minimum !== undefined ? { minimum } : {}),
      ...(maximum !== undefined ? { maximum } : {}),
      ...(multipleOf !== undefined && multipleOf > 0 ? { multipleOf } : {}),
      ...(defaultValue !== undefined ? { defaultValue } : {}),
    };
  }

  if (rawType === "string" || (!rawType && typeof prop.default === "string")) {
    const minLength = finiteNumber(prop.minLength);
    const maxLength = finiteNumber(prop.maxLength);
    return {
      key,
      label,
      ...(description ? { description } : {}),
      kind: "string",
      ...(minLength !== undefined && minLength >= 0 ? { minLength: Math.trunc(minLength) } : {}),
      ...(maxLength !== undefined && maxLength >= 0 ? { maxLength: Math.trunc(maxLength) } : {}),
      ...(typeof prop.pattern === "string" ? { pattern: prop.pattern } : {}),
      ...(typeof prop.format === "string" ? { format: prop.format } : {}),
      defaultValue: typeof prop.default === "string" ? prop.default : "",
    };
  }

  return null;
}

export function extractConfigSchemaFields(schema?: Record<string, unknown>): ConfigSchemaField[] {
  if (!isRecord(schema) || !isRecord(schema.properties)) return [];
  const out: ConfigSchemaField[] = [];

  for (const [key, rawProp] of Object.entries(schema.properties)) {
    if (out.length >= MAX_CONFIG_SCHEMA_FIELDS) break;
    if (!key || !isRecord(rawProp) || rawProp.format === "secret") continue;

    const scalar = extractScalarField(key, rawProp);
    if (scalar) {
      out.push(scalar);
      continue;
    }

    const label = typeof rawProp.title === "string" && rawProp.title.trim() ? rawProp.title.trim() : key;
    const description = typeof rawProp.description === "string" && rawProp.description.trim()
      ? rawProp.description.trim()
      : undefined;
    const rawType = typeof rawProp.type === "string" ? rawProp.type : undefined;

    if (rawType === "array") {
      const items = isRecord(rawProp.items) ? rawProp.items : {};
      if (items.format === "secret") continue;
      const itemEnum = Array.isArray(items.enum) && items.enum.length > 0 ? items.enum : undefined;
      const itemTypeRaw = typeof items.type === "string" ? items.type : "string";
      const itemType =
        itemTypeRaw === "number" || itemTypeRaw === "integer" || itemTypeRaw === "boolean"
          ? itemTypeRaw
          : "string";
      const minItems = finiteNumber(rawProp.minItems);
      const maxItems = finiteNumber(rawProp.maxItems);
      out.push({
        key,
        label,
        ...(description ? { description } : {}),
        kind: "array",
        itemType,
        ...(itemEnum ? { itemEnum } : {}),
        ...(minItems !== undefined && minItems >= 0 ? { minItems: Math.trunc(minItems) } : {}),
        ...(maxItems !== undefined && maxItems >= 0 ? { maxItems: Math.trunc(maxItems) } : {}),
        defaultValue: Array.isArray(rawProp.default) ? rawProp.default : [],
      });
      continue;
    }

    if (rawType === "object" && isRecord(rawProp.properties)) {
      const subFields: ConfigSchemaScalarField[] = [];
      for (const [subKey, subProp] of Object.entries(rawProp.properties)) {
        if (subFields.length >= 16) break;
        if (!subKey || !isRecord(subProp)) continue;
        const parsedSub = extractScalarField(subKey, subProp);
        if (parsedSub) subFields.push(parsedSub);
      }
      if (subFields.length > 0) {
        out.push({
          key,
          label,
          ...(description ? { description } : {}),
          kind: "object",
          subFields,
          defaultValue: isRecord(rawProp.default) ? { ...rawProp.default } : {},
        });
      }
    }
  }

  return out;
}

export function coerceScalarFieldValue(
  field: ConfigSchemaScalarField,
  rawValue: unknown,
): { ok: true; value: unknown } | { ok: false } {
  if (field.kind === "boolean") {
    return { ok: true, value: Boolean(rawValue) };
  }
  if (field.kind === "enum") {
    const direct = field.options.find((opt) => opt === rawValue);
    if (direct !== undefined) return { ok: true, value: direct };
    if (typeof rawValue === "string") {
      const byString = field.options.find((opt) => String(opt) === rawValue);
      if (byString !== undefined) return { ok: true, value: byString };
    }
    return { ok: false };
  }
  if (field.kind === "string") {
    let str = typeof rawValue === "string" ? rawValue : String(rawValue ?? "");
    if (field.maxLength !== undefined && str.length > field.maxLength) {
      str = str.slice(0, field.maxLength);
    }
    if (field.minLength !== undefined && str.length < field.minLength) {
      return { ok: false };
    }
    return { ok: true, value: str };
  }
  const parsed = typeof rawValue === "number"
    ? rawValue
    : typeof rawValue === "string" && rawValue.trim() !== ""
      ? Number(rawValue.trim())
      : Number.NaN;
  if (!Number.isFinite(parsed)) return { ok: false };
  let num = field.kind === "integer" ? Math.trunc(parsed) : parsed;
  if (field.minimum !== undefined && num < field.minimum) num = field.minimum;
  if (field.maximum !== undefined && num > field.maximum) num = field.maximum;
  if (field.kind === "integer") num = Math.trunc(num);
  return { ok: true, value: num };
}

export function coerceConfigFieldValue(
  field: ConfigSchemaField,
  rawValue: unknown,
): { ok: true; value: unknown } | { ok: false } {
  if (field.kind === "array") {
    const tokens = Array.isArray(rawValue)
      ? rawValue
      : typeof rawValue === "string"
        ? rawValue.split(/[,\n]/).map((s) => s.trim()).filter((s) => s !== "")
        : null;
    if (!tokens) return { ok: false };
    const coerced: unknown[] = [];
    for (const token of tokens) {
      if (field.maxItems !== undefined && coerced.length >= field.maxItems) break;
      if (field.itemEnum) {
        const found = field.itemEnum.find((opt) => opt === token || String(opt) === String(token));
        if (found !== undefined) coerced.push(found);
        continue;
      }
      if (field.itemType === "boolean") {
        coerced.push(token === true || token === "true" || token === "1");
      } else if (field.itemType === "number" || field.itemType === "integer") {
        const n = typeof token === "number" ? token : Number(String(token).trim());
        if (Number.isFinite(n)) coerced.push(field.itemType === "integer" ? Math.trunc(n) : n);
      } else {
        coerced.push(String(token));
      }
    }
    if (field.minItems !== undefined && coerced.length < field.minItems) return { ok: false };
    return { ok: true, value: coerced };
  }

  if (field.kind === "object") {
    if (!isRecord(rawValue)) return { ok: false };
    const next: Record<string, unknown> = {};
    for (const sub of field.subFields) {
      if (!Object.prototype.hasOwnProperty.call(rawValue, sub.key)) continue;
      const res = coerceScalarFieldValue(sub, rawValue[sub.key]);
      if (res.ok) next[sub.key] = res.value;
    }
    return { ok: true, value: next };
  }

  return coerceScalarFieldValue(field, rawValue);
}
