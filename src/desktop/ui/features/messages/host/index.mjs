import { messagesV1 } from "@fuyu/plugin-services";
import { defineBuiltinSeam } from "../../../../../../packages/plugin-base/src/app/builtinSeam.mjs";
import { createNoticeDelivery } from "./delivery.mjs";
import { BUILTIN_MESSAGE_SOURCES, clearParamsOf, normalizeArrivalNotice } from "./sources.mjs";

export const name = "messages";
export const inject = { island: { required: false } };

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function messagesError(code, message) {
  return Object.assign(new Error(message), { code });
}

function islandOf(ctx) {
  const island = ctx.island;
  return island && typeof island.notify === "function" ? island : null;
}

function configuredBuiltin(builtin, config) {
  if (!isObject(config)) return builtin;
  const key = builtin.id === "qqMail" ? "mail" : builtin.id;
  return typeof config[key] === "boolean" ? { ...builtin, enabled: config[key] } : builtin;
}

function validateMessageSource(spec, seq) {
  if (!isObject(spec) || typeof spec.id !== "string" || spec.id.trim() === "") {
    throw messagesError("bad-params", "messageSources.register needs a non-empty string id");
  }
  const hasLabel =
    typeof spec.label === "string" ||
    (isObject(spec.label) && typeof spec.label.zh === "string" && typeof spec.label.en === "string");
  if (!hasLabel) {
    throw messagesError("bad-params", `message source ${spec.id} needs a label (string or { zh, en })`);
  }
  const id = spec.id.trim();
  const builtinDef = BUILTIN_MESSAGE_SOURCES.find((item) => item.id === id);
  return {
    id,
    label: spec.label,
    builtin: spec.builtin === true,
    pluginId: typeof spec.pluginId === "string" && spec.pluginId.trim() !== "" ? spec.pluginId.trim() : undefined,
    enabled: spec.enabled !== false,
    order: typeof spec.order === "number" && Number.isFinite(spec.order) ? spec.order : builtinDef ? builtinDef.order : 100,
    status: typeof spec.status === "function" ? spec.status : undefined,
    hasClear: typeof spec.clear === "function",
    registeredSeq: seq,
  };
}

export function apply(ctx, config = {}) {
  let provider = null;
  const counts = new Map();
  let regSeq = 0;

  const baseSources = new Map();
  for (const builtin of BUILTIN_MESSAGE_SOURCES) {
    baseSources.set(builtin.id, configuredBuiltin(builtin, config));
  }

  const resolveTopSpecs = () => {
    const stacks = new Map();
    for (const [id, builtin] of baseSources.entries()) {
      stacks.set(id, [{ spec: builtin, entry: null, seq: 0 }]);
    }
    const dynamicEntries = seam.list().map((entry, idx) => {
      const data = isObject(entry.data) ? entry.data : {};
      const id = typeof data.id === "string" && data.id.trim() ? data.id.trim() : entry.id;
      const builtinDef = BUILTIN_MESSAGE_SOURCES.find((item) => item.id === id);
      const spec = {
        id,
        label: data.label ?? { zh: id, en: id },
        builtin: data.builtin === true,
        pluginId: typeof data.pluginId === "string" && data.pluginId.trim() ? data.pluginId.trim() : entry.plugin && entry.plugin !== "host" ? entry.plugin : undefined,
        enabled: data.enabled !== false,
        order: typeof data.order === "number" && Number.isFinite(data.order) ? data.order : builtinDef ? builtinDef.order : entry.order ?? 100,
        status: typeof data.status === "function" ? data.status : undefined,
        hasClear: data.hasClear === true,
      };
      const seq = typeof data.registeredSeq === "number" ? data.registeredSeq : idx + 1;
      return { id, spec, entry, seq };
    });
    dynamicEntries.sort((a, b) => a.seq - b.seq);
    for (const item of dynamicEntries) {
      let stack = stacks.get(item.id);
      if (!stack) stacks.set(item.id, (stack = []));
      stack.push(item);
    }
    return stacks;
  };

  const listSources = () => {
    const stacks = resolveTopSpecs();
    const items = [];
    for (const [id, stack] of stacks.entries()) {
      if (stack.length === 0) continue;
      const top = stack[stack.length - 1].spec;
      const isBuiltinId = BUILTIN_MESSAGE_SOURCES.some((item) => item.id === id);
      let customStatus = null;
      if (top.status) {
        try {
          customStatus = top.status();
        } catch {}
      }
      const runtimeCount = counts.get(top.id) ?? 0;
      const unreadCount =
        typeof customStatus?.unreadCount === "number" && Number.isFinite(customStatus.unreadCount)
          ? Math.max(0, Math.floor(customStatus.unreadCount))
          : runtimeCount;
      const pending = typeof customStatus?.pending === "boolean" ? customStatus.pending : unreadCount > 0;
      const enabled = typeof customStatus?.enabled === "boolean" ? customStatus.enabled : top.enabled !== false;
      items.push(
        Object.freeze({
          id: top.id,
          label: top.label,
          builtin: isBuiltinId || top.builtin === true,
          enabled,
          unreadCount,
          pending,
          order: top.order,
          ...(isBuiltinId && !top.builtin ? { replacedBy: top.pluginId ?? top.id } : {}),
        }),
      );
    }
    items.sort((a, b) => a.order - b.order || a.id.localeCompare(b.id));
    return { sources: Object.freeze(items) };
  };

  const deliver = createNoticeDelivery(ctx, () => islandOf(ctx));

  const notifyArrival = (rawNotice, caller) => {
    const notice = normalizeArrivalNotice(rawNotice);
    counts.set(notice.source, (counts.get(notice.source) ?? 0) + 1);
    provider?.emit("arrived", notice);
    const showing = deliver(notice, caller);
    provider?.emit("changed", {});
    return showing.then(
      (shown) => ({ shown, receivedAt: notice.receivedAt }),
      () => ({ shown: false, receivedAt: notice.receivedAt }),
    );
  };

  const clearSources = async (rawParams) => {
    const { source } = clearParamsOf(rawParams);
    const stacks = resolveTopSpecs();
    if (source) {
      counts.delete(source);
      const stack = stacks.get(source);
      const top = stack?.[stack.length - 1];
      if (top?.entry?.invoke && top.spec.hasClear) await top.entry.invoke({ op: "clear" });
    } else {
      counts.clear();
      for (const stack of stacks.values()) {
        const top = stack[stack.length - 1];
        if (top?.entry?.invoke && top.spec.hasClear) await top.entry.invoke({ op: "clear" });
      }
    }
    provider?.emit("changed", {});
    return { ok: true };
  };

  const seam = defineBuiltinSeam(ctx, {
    point: "messages.sources/v1",
    legacySeam: "messages.sources",
    accessor: "messageSources",
    service: "messages/v1",
    stackDuplicate: true,
    onChange: () => provider?.emit("changed", {}),
    toContribution: (rawSpec) => {
      const data = validateMessageSource(rawSpec, ++regSeq);
      return {
        id: data.id,
        order: data.order,
        data,
        handler: async (payload) => {
          if (payload?.op === "clear") return rawSpec.clear ? await rawSpec.clear() : undefined;
          if (payload?.op === "open") return rawSpec.open ? await rawSpec.open(payload.params) : undefined;
          if (payload?.op === "status") return rawSpec.status ? await rawSpec.status() : null;
          return rawSpec.status ? await rawSpec.status() : null;
        },
      };
    },
    legacyMethods: () => ({
      sources: listSources,
      notify: notifyArrival,
      clear: clearSources,
    }),
  });

  const pressed = ({ pluginId, action }) => provider?.emit("action", { pluginId, source: pluginId, action });
  islandOf(ctx)?.onNoticeAction(pressed);
  ctx.rust.on("messages.noticeAction", (event) => {
    if (typeof event?.pluginId === "string" && typeof event.action === "string") pressed(event);
  });

  provider = ctx.services.provide(messagesV1, {
    sources: () => ({ sources: [...listSources().sources] }),
    notify: (notice, caller) => notifyArrival(notice, caller),
    clear: (params) => clearSources(params),
  });
}
