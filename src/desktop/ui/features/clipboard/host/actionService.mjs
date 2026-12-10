import { resolveClipboardActionLabel } from "./actions.mjs";

export const MAX_WIRE_TEXT = 200_000;
export const MAX_WIRE_FILES = 100;
const KINDS = new Set(["text", "image", "files"]);
const SURFACES = new Set(["clipboard", "selection"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function actionError(code, message) {
  return Object.assign(new Error(message), { code });
}

export function wireItemOf(params, method) {
  const item = params?.item;
  if (!isObject(item) || typeof item.id !== "string" || !KINDS.has(item.kind) || (item.text !== undefined && typeof item.text !== "string")) {
    throw actionError("bad-params", `clipboard.actions/v1.${method} needs { item: { id, kind, text? } }`);
  }
  const text = typeof item.text === "string" ? item.text : undefined;
  const cut = text !== undefined && text.length > MAX_WIRE_TEXT;
  const now = Date.now();
  return {
    id: item.id,
    kind: item.kind,
    hash: "",
    createdAt: now,
    copiedAt: now,
    preview: typeof item.preview === "string" ? item.preview.slice(0, 200) : (text ?? "").slice(0, 200),
    ...(text === undefined ? {} : { text: cut ? text.slice(0, MAX_WIRE_TEXT) : text }),
    ...(typeof item.path === "string" && item.path !== "" ? { path: item.path } : {}),
    ...(Array.isArray(item.files) ? { files: item.files.filter((file) => typeof file === "string" && file !== "").slice(0, MAX_WIRE_FILES) } : {}),
    ...(item.masked === true ? { masked: true } : {}),
    ...(item.truncated === true || cut ? { truncated: true } : {}),
  };
}

const surfaceOf = (params) => (SURFACES.has(params?.surface) ? params.surface : "clipboard");
const localeOf = (params) => (params?.locale === "en" ? "en" : "zh");

export function actionEntryOf(spec, locale) {
  const note = spec.note === undefined ? "" : resolveClipboardActionLabel(spec.note, locale);
  return {
    id: spec.id,
    label: resolveClipboardActionLabel(spec.label, locale),
    note: note === "" ? null : note,
    icon: spec.icon,
    group: spec.group,
    keywords: [...spec.keywords],
    order: spec.order,
  };
}

export function resultTextOf(value) {
  const text = typeof value === "string" ? value : typeof value?.text === "string" ? value.text : null;
  return { text: text === null || text.trim() === "" ? null : text };
}

export function clipboardActionsService(registry) {
  return {
    actions: (params) => {
      const item = wireItemOf(params, "actions");
      const locale = localeOf(params);
      return { actions: registry.forItem(item, surfaceOf(params)).map((spec) => actionEntryOf(spec, locale)) };
    },
    run: async (params) => {
      const item = wireItemOf(params, "run");
      const id = params?.id;
      if (typeof id !== "string" || id === "") throw actionError("bad-params", "clipboard.actions/v1.run needs the action id");
      const surface = surfaceOf(params);
      if (!registry.forItem(item, surface).some((spec) => spec.id === id)) throw actionError("not-found", `clipboard action ${id} is not registered for this item`);
      try {
        return resultTextOf(await registry.run(id, { item, locale: localeOf(params), surface }));
      } catch (error) {
        throw actionError("failed", error instanceof Error ? error.message : String(error));
      }
    },
  };
}
