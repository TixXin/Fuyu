import { screenshotActionsV1 } from "@fuyu/plugin-services";
import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";

export const name = "screenshot";

const ACTION_ID = /^[a-z][a-z0-9._-]{0,62}$/;
const ICONS = new Set(["inbox", "bot", "sparkles", "share", "copy", "pin", "wand", "notebook", "list-todo"]);
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function actionError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

function normalizeLabel(value, field) {
  if (typeof value === "string" && value.trim()) {
    const text = value.trim();
    return { "zh-CN": text, en: text };
  }
  if (isObject(value) && typeof value["zh-CN"] === "string" && value["zh-CN"].trim() && typeof value.en === "string" && value.en.trim()) {
    return { "zh-CN": value["zh-CN"].trim(), en: value.en.trim() };
  }
  throw actionError("bad-params", `${field} must be a non-empty string or { "zh-CN", en }`);
}

function normalizeSource(value) {
  if (!isObject(value) || typeof value.app !== "string" || !value.app.trim()) return null;
  const text = (field) => (typeof value[field] === "string" && value[field].trim() ? value[field].trim() : null);
  return { app: value.app.trim(), title: text("title"), url: text("url") };
}

function normalizeRunResult(result) {
  if (typeof result === "string" && result.trim()) {
    return { message: result.trim(), dismiss: false };
  }
  if (isObject(result)) {
    const message = typeof result.message === "string" && result.message.trim() ? result.message.trim() : null;
    return { message, dismiss: result.dismiss === true };
  }
  return { message: null, dismiss: false };
}

const actionIdOf = (entry) => (typeof entry?.data?.id === "string" && entry.data.id ? entry.data.id : entry.id);

function toScreenshotContribution(spec, _caller, handle) {
  if (!isObject(spec) || typeof spec.id !== "string" || !ACTION_ID.test(spec.id)) {
    throw actionError("bad-params", "a screenshot action needs an id matching /^[a-z][a-z0-9._-]{0,62}$/");
  }
  if (handle.list().some((entry) => actionIdOf(entry) === spec.id)) {
    throw actionError("conflict", `screenshot action ${spec.id} is already registered`, { id: spec.id });
  }
  if (typeof spec.run !== "function") {
    throw actionError("bad-params", `screenshot action ${spec.id} must provide a run function`);
  }
  const label = normalizeLabel(spec.label, `screenshot action ${spec.id} label`);
  const disabledTitle = spec.disabledTitle === undefined ? undefined : normalizeLabel(spec.disabledTitle, `screenshot action ${spec.id} disabledTitle`);
  const icon = typeof spec.icon === "string" && ICONS.has(spec.icon) ? spec.icon : "sparkles";
  const order = typeof spec.order === "number" && Number.isFinite(spec.order) ? spec.order : 100;
  return {
    id: spec.id,
    order,
    data: {
      id: spec.id,
      label,
      ...(disabledTitle ? { disabledTitle } : {}),
      icon,
      order,
      disabled: spec.disabled,
      keeps: spec.keeps === true,
      ...(spec.readsText === true ? { readsText: true } : {}),
    },
    handler: async (context) => {
      if (!isObject(context) || typeof context.path !== "string" || !context.path.trim()) {
        throw actionError("bad-params", `screenshot action ${spec.id} needs { path }`);
      }
      const result = await spec.run({
        path: context.path,
        saved: context.saved === true,
        thumbnail: typeof context.thumbnail === "string" ? context.thumbnail : null,
        text: typeof context.text === "string" ? context.text : null,
        source: normalizeSource(context.source),
        locale: context.locale === "en" ? "en" : "zh-CN",
      });
      return normalizeRunResult(result);
    },
  };
}

export function apply(ctx) {
  let provider = null;
  const listActions = () =>
    seam.list().map((entry) => {
      const data = isObject(entry.data) ? entry.data : {};
      const id = actionIdOf(entry);
      const label = isObject(data.label) ? data.label : typeof data.label === "string" ? { "zh-CN": data.label, en: data.label } : { "zh-CN": id, en: id };
      const order = typeof data.order === "number" && Number.isFinite(data.order) ? data.order : entry.order ?? 100;
      const icon = typeof data.icon === "string" && ICONS.has(data.icon) ? data.icon : "sparkles";
      return {
        id,
        label,
        ...(data.disabledTitle ? { disabledTitle: data.disabledTitle } : {}),
        icon,
        order,
        disabled: typeof data.disabled === "function" ? Boolean(data.disabled()) : data.disabled === true,
        keeps: data.keeps === true,
        ...(data.readsText === true ? { readsText: true } : {}),
      };
    });

  const runAction = async (id, context) => {
    const entry = typeof id === "string" ? seam.list().find((item) => actionIdOf(item) === id) : null;
    if (!entry) throw actionError("not-found", `screenshot action ${String(id)} is not registered`, { id });
    const disabled = typeof entry.data?.disabled === "function" ? Boolean(entry.data.disabled()) : entry.data?.disabled === true;
    if (disabled) throw actionError("disabled", `screenshot action ${actionIdOf(entry)} is currently disabled`, { id: actionIdOf(entry) });
    if (!entry.invoke) throw actionError("not-found", `screenshot action ${actionIdOf(entry)} cannot be invoked`, { id: actionIdOf(entry) });
    return normalizeRunResult(await entry.invoke(context));
  };

  const seam = defineBuiltinSeam(ctx, {
    point: "screenshot.actions/v1",
    legacySeam: "screenshot.actions",
    accessor: "screenshotActions",
    service: "screenshot.actions/v1",
    onChange: () => provider?.emit("changed", { actions: listActions() }),
    toContribution: toScreenshotContribution,
    legacyMethods: () => ({ list: listActions, run: runAction }),
  });

  provider = ctx.services.provide(screenshotActionsV1, {
    list: () => ({ actions: listActions() }),
    run: (params) => {
      const id = typeof params?.id === "string" ? params.id : "";
      return runAction(id, params?.context);
    },
  });
}
