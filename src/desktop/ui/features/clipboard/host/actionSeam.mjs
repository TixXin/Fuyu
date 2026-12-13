import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const VALID_GROUPS = new Set(["paste", "entry", "record"]);
const SURFACES = new Set(["clipboard", "selection"]);
const DEFAULT_SURFACES = Object.freeze(["clipboard"]);
const ITEM_KINDS = new Set(["text", "image", "files"]);
const DEFAULT_KINDS = Object.freeze(["text"]);

function actionError(code, message) {
  return Object.assign(new Error(message), { code });
}

function normalizeSpec(spec) {
  if (!isObject(spec) || typeof spec.id !== "string" || spec.id.trim() === "") {
    throw actionError("bad-params", "clipboardActions.register needs a non-empty string id");
  }
  if (typeof spec.run !== "function") {
    throw actionError("bad-params", `clipboard action ${spec.id} needs a run(context) function`);
  }
  const hasLabel =
    typeof spec.label === "function" ||
    (isObject(spec.label) && typeof spec.label.zh === "string" && typeof spec.label.en === "string");
  if (!hasLabel) {
    throw actionError("bad-params", `clipboard action ${spec.id} needs a label ({ zh, en } or function)`);
  }
  if (spec.match !== undefined && typeof spec.match !== "function") {
    throw actionError("bad-params", `clipboard action ${spec.id} match must be a function when given`);
  }
  if (spec.surfaces !== undefined && (!Array.isArray(spec.surfaces) || spec.surfaces.length === 0 || !spec.surfaces.every((surface) => SURFACES.has(surface)))) {
    throw actionError("bad-params", `clipboard action ${spec.id} surfaces must list "clipboard" and/or "selection"`);
  }
  if (spec.kinds !== undefined && (!Array.isArray(spec.kinds) || spec.kinds.length === 0 || !spec.kinds.every((kind) => ITEM_KINDS.has(kind)))) {
    throw actionError("bad-params", `clipboard action ${spec.id} kinds must list "text", "image" and/or "files"`);
  }
  const group = VALID_GROUPS.has(spec.group) ? spec.group : "entry";
  const keywords = Array.isArray(spec.keywords)
    ? spec.keywords.filter((word) => typeof word === "string" && word.trim() !== "")
    : [];
  const id = spec.id.trim();
  const order = typeof spec.order === "number" && Number.isFinite(spec.order) ? spec.order : 100;
  return {
    id,
    label: spec.label,
    note: spec.note,
    icon: typeof spec.icon === "string" && spec.icon.trim() !== "" ? spec.icon.trim() : "wand",
    group,
    keywords: Object.freeze(keywords),
    order,
    surfaces: spec.surfaces === undefined ? DEFAULT_SURFACES : Object.freeze([...new Set(spec.surfaces)]),
    kinds: spec.kinds === undefined ? DEFAULT_KINDS : Object.freeze([...new Set(spec.kinds)]),
    match: spec.match,
  };
}

function entryToAction(entry) {
  const data = isObject(entry.data) ? entry.data : {};
  const id = typeof data.id === "string" && data.id.trim() ? data.id.trim() : entry.id;
  const group = VALID_GROUPS.has(data.group) ? data.group : "entry";
  const keywords = Array.isArray(data.keywords)
    ? data.keywords.filter((word) => typeof word === "string" && word.trim() !== "")
    : [];
  const surfaces = Array.isArray(data.surfaces) && data.surfaces.length > 0 && data.surfaces.every((s) => SURFACES.has(s))
    ? Object.freeze([...new Set(data.surfaces)])
    : DEFAULT_SURFACES;
  const kinds = Array.isArray(data.kinds) && data.kinds.length > 0 && data.kinds.every((k) => ITEM_KINDS.has(k))
    ? Object.freeze([...new Set(data.kinds)])
    : DEFAULT_KINDS;
  const order = typeof data.order === "number" && Number.isFinite(data.order) ? data.order : entry.order ?? 100;
  return Object.freeze({
    id,
    label: data.label ?? { zh: id, en: id },
    note: data.note,
    icon: typeof data.icon === "string" && data.icon.trim() !== "" ? data.icon.trim() : "wand",
    group,
    keywords: Object.freeze(keywords),
    order,
    surfaces,
    kinds,
    match: typeof data.match === "function" ? data.match : undefined,
    run: (context) => {
      if (!entry.invoke) throw actionError("not-found", `clipboard action ${id} cannot be invoked`);
      return entry.invoke(context);
    },
  });
}

export function createClipboardActionSeam(ctx, { onChange } = {}) {
  const list = () => {
    const byId = new Map();
    for (const entry of seam.list()) {
      const action = entryToAction(entry);
      byId.set(action.id, action);
    }
    return Object.freeze([...byId.values()].sort((a, b) => a.order - b.order || a.id.localeCompare(b.id)));
  };

  const forItem = (item, surface = "clipboard") => {
    if (!item) return [];
    const matched = [];
    for (const spec of list()) {
      if (!spec.surfaces.includes(surface) || !spec.kinds.includes(item.kind ?? "text")) continue;
      try {
        if (!spec.match || spec.match(item) === true) matched.push(spec);
      } catch {}
    }
    return matched;
  };

  const run = async (id, context) => {
    const spec = list().find((item) => item.id === id);
    if (!spec) throw actionError("not-found", `clipboard action ${id} is not registered`);
    return await spec.run(context);
  };

  const seam = defineBuiltinSeam(ctx, {
    point: "clipboard.actions/v1",
    legacySeam: "clipboard.actions",
    accessor: "clipboardActions",
    services: ["clipboard/v1", "clipboard.actions/v1"],
    replaceDuplicate: true,
    onChange: () => onChange?.(),
    toContribution: (rawSpec) => {
      const normalized = normalizeSpec(rawSpec);
      return {
        id: normalized.id,
        logicalId: normalized.id,
        order: normalized.order,
        data: normalized,
        handler: (context) => rawSpec.run(context),
      };
    },
    legacyMethods: () => ({ list, forItem, run }),
  });

  return Object.freeze({
    seam,
    register: (spec) => seam.register(spec),
    list,
    forItem,
    run,
  });
}
