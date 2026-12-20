import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { DESKTOP_WIDGETS_STORAGE_KEY } from "../../../src/desktop/ui/features/desktop-widgets/types.ts";

export const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
export const SERVICES = import.meta.resolve("@fuyu/plugin-services");

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
export async function until(check, ms = 6000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await check()) return true;
    await sleep(20);
  }
  return Boolean(await check());
}

export const RETINA_DISPLAY = {
  id: "0:3024x1964@0,0",
  monitorKey: "0,0:1512x982",
  name: "Built-in Retina Display",
  primary: true,
  bounds: { x: 0, y: 0, width: 3024, height: 1964 },
  workArea: { x: 0, y: 32, width: 3024, height: 1900 },
  scaleFactor: 2,
  logicalWorkWidth: 1512,
  logicalWorkHeight: 950,
};

export const SECOND_DISPLAY = {
  id: "1:2560x1440@3024,0",
  monitorKey: "1512,0:2560x1440",
  name: "Studio Display",
  primary: false,
  bounds: { x: 3024, y: 0, width: 2560, height: 1440 },
  workArea: { x: 3024, y: 0, width: 2560, height: 1400 },
  scaleFactor: 1,
  logicalWorkWidth: 2560,
  logicalWorkHeight: 1400,
};

export const TINY_DISPLAY = {
  id: "2:360x240@5584,0",
  monitorKey: "4072,0:360x240",
  name: "Mini Display",
  primary: false,
  bounds: { x: 5584, y: 0, width: 360, height: 240 },
  workArea: { x: 5584, y: 0, width: 360, height: 240 },
  scaleFactor: 1,
  logicalWorkWidth: 360,
  logicalWorkHeight: 240,
};

export function createMockDesktopRust({ displays = [RETINA_DISPLAY, SECOND_DISPLAY], initialRaw = null, autoApprove = true } = {}) {
  let raw = initialRaw;
  let visible = false;
  const grants = new Map();
  const grantPrompts = [];
  const handlers = new Map();

  const emitRustEvent = (name, data) => {
    const fn = handlers.get("event");
    if (fn) fn({ name, data });
  };

  const rpc = {
    handle(method, fn) {
      handlers.set(method, fn);
      return () => handlers.delete(method);
    },
    async call(method, params = {}) {
      if (method === "desktopWidgets.state") {
        return { supported: true, open: visible, visible, builtinEnabled: true, raw, displays };
      }
      if (method === "desktopWidgets.mutate") {
        const expected = params.before ?? null;
        if (raw !== expected) return { conflict: true, current: raw };
        raw = params.after;
        try {
          const parsed = JSON.parse(raw);
          visible = Boolean(parsed.enabled) && Array.isArray(parsed.widgets) && parsed.widgets.some((w) => w.hidden !== true);
        } catch {
          visible = false;
        }
        return { conflict: false, current: raw };
      }
      if (method === "desktopWidgets.grantStatus") {
        return { granted: grants.get(params.pluginId) === true };
      }
      if (method === "desktopWidgets.ensureAddGrant") {
        if (grants.get(params.pluginId) === true) return { granted: true };
        grantPrompts.push({ ...params });
        if (params.prompt === false || !autoApprove) return { granted: false };
        grants.set(params.pluginId, true);
        return { granted: true };
      }
      if (method === "desktopWidgets.clearGrant") {
        const cleared = grants.delete(params.pluginId);
        return { cleared };
      }
      if (method === "desktopWidgets.syncOwnedWidgets") {
        return true;
      }
      if (method === "systemControl.displays") {
        return displays.map(({ id, name, primary, bounds, workArea, scaleFactor }) => ({
          id,
          name,
          primary,
          bounds,
          workArea,
          scaleFactor,
        }));
      }
      if (method === "pluginKernel.syncHotkeys") {
        return null;
      }
      throw Object.assign(new Error(`Rust has no method ${method}`), { code: "no-method" });
    },
  };

  return {
    rpc,
    grants,
    grantPrompts,
    getRaw: () => raw,
    setExternalRaw(nextRaw) {
      raw = nextRaw;
      emitRustEvent("settings.changed", { keys: [DESKTOP_WIDGETS_STORAGE_KEY] });
    },
    setAutoApprove(next) {
      autoApprove = next;
    },
  };
}

export function writeJson(root, rel, value) {
  const full = join(root, rel);
  mkdirSync(dirname(full), { recursive: true });
  writeFileSync(full, typeof value === "string" ? value : JSON.stringify(value, null, 2));
}

export function pluginManifest(
  name,
  {
    slots = ["desktop.widget/v1"],
    permissions = [],
    experimental = ["fuyu.desktop-widgets/v1"],
    withClient = true,
    desktopWidgets = undefined,
    widgets = ["card"],
  } = {},
) {
  const owner = name.startsWith("@") ? name.split("/")[0].slice(1) : "ann";
  const resolvedDesktopWidgets =
    desktopWidgets === null
      ? null
      : desktopWidgets !== undefined
        ? desktopWidgets
        : withClient
          ? { widgets }
          : null;
  return {
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.3.18-beta.3" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": `组件-${name}`, en: `Widget ${name}` },
      description: { "zh-CN": "测试组件", en: "Test widget" },
      icon: "icon.svg",
      categories: ["utilities"],
      host: "host.mjs",
      ...(withClient ? { client: { desktop: "desktop.mjs" } } : {}),
      ...(resolvedDesktopWidgets ? { desktopWidgets: resolvedDesktopWidgets } : {}),
      ...(slots.length ? { slots } : {}),
      inject: { required: ["clients", "fuyu.desktop-widgets/v1"] },
      ...(experimental.length ? { experimental } : {}),
      ...(permissions.length ? { permissions } : {}),
    },
  };
}

export const PROBE_HOST = `import { fuyuDesktopWidgetsV1 } from ${JSON.stringify(SERVICES)};
export const inject = ["clients", "fuyu.desktop-widgets/v1"];
export function apply(ctx) {
  const svc = ctx.services.get(fuyuDesktopWidgetsV1);
  const events = [];
  const stops = [
    svc.on("instanceAdded", (data) => events.push({ type: "instanceAdded", data })),
    svc.on("instanceRemoved", (data) => events.push({ type: "instanceRemoved", data })),
    svc.on("instanceChanged", (data) => events.push({ type: "instanceChanged", data })),
  ];
  ctx.effect(() => () => stops.forEach((s) => s()));
  ctx.clients.handle("status", () => svc.status());
  ctx.clients.handle("list", () => svc.list());
  ctx.clients.handle("add", (params) => svc.add(params));
  ctx.clients.handle("update", (params) => svc.update(params));
  ctx.clients.handle("remove", (params) => svc.remove(params));
  ctx.clients.handle("events", () => [...events]);
}
`;

export const PROBE_DESKTOP = `export default function apply(ctx) {
  ctx.slots.add("desktop.widget/v1", { id: "card", label: "Card", sizes: ["s", "m"], defaultSize: "s", component: () => null });
}
`;
