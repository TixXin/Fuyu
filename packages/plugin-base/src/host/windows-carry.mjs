import { statSync } from "node:fs";
import { fiberEntry } from "./owner.mjs";
import { SOURCE } from "./sources-key.mjs";
import { fiberStateName } from "./status.mjs";
import { dropRecord, MAX_WINDOWS_PER_PLUGIN, syncSuppressed } from "./windowsHelpers.mjs";

const CARRY_SETTLE_MS = 20_000;

function stampOf(file) {
  try {
    const { size, mtimeMs } = statSync(file);
    return `${size}-${Math.round(mtimeMs)}`;
  } catch {
    return null;
  }
}

export function windowRevision(entry) {
  const meta = entry?.options?.[SOURCE];
  if (!meta || meta.rejected || typeof meta.version !== "string") return null;
  const clients = (meta.clients ?? []).map(({ window, file }) => [window, file, stampOf(file)]);
  return JSON.stringify([meta.source ?? null, meta.version, meta.official === true, [...(meta.permissions ?? [])].sort(), clients]);
}

export function followOpened(record, info) {
  for (const field of ["width", "height", "x", "y"]) {
    if (Number.isFinite(info?.[field])) record.desired[field] = record.state[field] = info[field];
  }
}

export function desiredFrom(info) {
  return {
    pluginId: info.pluginId,
    id: info.windowId,
    title: info.title,
    kind: info.kind,
    layer: info.layer,
    width: info.width,
    height: info.height,
    x: info.x ?? null,
    y: info.y ?? null,
    alwaysOnTop: info.alwaysOnTop === true,
    aboveFullscreen: info.aboveFullscreen === true,
    nonActivating: info.nonActivating === true,
    frameless: info.frameless === true,
    contentProtected: info.contentProtected === true,
    opacity: info.opacity,
    displayId: info.displayId ?? null,
    anchor: info.anchor ?? null,
    interactiveRects: info.interactiveRects?.length ? info.interactiveRects : null,
    clickThrough: info.clickThrough === true,
    resizable: info.resizable === true,
    visible: info.visible !== false,
    focusable: info.focusable !== false,
    ...(info.ownerWidgetInstanceId ? { ownerWidgetInstanceId: info.ownerWidgetInstanceId } : {}),
  };
}

async function claim(manager, fiber, entry) {
  await Promise.resolve();
  const revision = (entry.innerFiber ?? entry.outerFiber)?.uid === fiber.uid ? windowRevision(entry) : null;
  if (!revision) return;
  const owner = entry.options.id;
  const answer = await manager.callRpc("pluginKernel.windowClaim", { pluginId: owner, revision });
  const windows = Array.isArray(answer?.windows) ? answer.windows : [];
  if (windows.length === 0) return;
  const running = fiberStateName(fiber) === "running";
  for (const info of windows) {
    const bucket = manager.windows.get(owner);
    if (bucket?.has(info.windowId)) continue;
    if (!running || [...(bucket?.values() ?? [])].some((record) => record.carried === undefined)) {
      await retire(manager, owner, info.windowId);
      continue;
    }
    const record = manager.track(fiber.ctx, owner, info.windowId, desiredFrom(info));
    record.carried = Date.now();
    syncSuppressed(record, info);
    if (info.visible !== false && !record.state.visible) {
      await manager.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: info.windowId, action: "hide" });
    }
    manager.deliverEvent({ pluginId: owner, windowId: info.windowId, type: "restored" });
  }
  manager.emitChanged(owner);
}

export function installWindowCarry(manager, ctx) {
  return ctx.on("internal/status", (fiber) => {
    if (fiberStateName(fiber) !== "running") return;
    const entry = fiberEntry(fiber);
    if (entry) void claim(manager, fiber, entry).catch((error) => ctx.logger?.warn?.(error));
  });
}

export function leftovers(bucket) {
  const unused = [...bucket.values()].filter((record) => record.carried);
  const recent = unused.filter((record) => Date.now() - record.carried < CARRY_SETTLE_MS);
  const leaving = recent.length === 0 && bucket.size >= MAX_WINDOWS_PER_PLUGIN ? unused.slice(0, 1) : recent;
  return leaving.map((record) => record.id);
}

export async function retire(manager, owner, id) {
  const key = `${owner}\n${id}`;
  manager.retired.add(key);
  void dropRecord(manager.windows, owner, id)?.stopEffect?.();
  try {
    await manager.callRpc("pluginKernel.windowControl", { pluginId: owner, windowId: id, action: "close" });
  } catch {
    manager.retired.delete(key);
  }
}
