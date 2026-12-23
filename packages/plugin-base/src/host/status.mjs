import { FiberState } from "cordis";
import { runAs } from "./access.mjs";
import { kindOf } from "./gate.mjs";
import { restrictedEntry } from "./official-option.mjs";
import { SOURCE } from "./sources.mjs";

export const FIBER_UNLOADING_STATE = "unloading";

const STATES = Object.freeze({
  [FiberState.PENDING]: "pending",
  [FiberState.LOADING]: "loading",
  [FiberState.ACTIVE]: "running",
  [FiberState.FAILED]: "failed",
  [FiberState.DISPOSED]: "stopped",
  [FiberState.UNLOADING]: FIBER_UNLOADING_STATE,
});

export const IMPORT_ERROR = Symbol("plugin-base.importError");

export function fiberStateName(fiber) {
  return STATES[fiber?.state] ?? "pending";
}

export function isPluginUnloading(ctx) {
  return fiberStateName(ctx?.fiber) === FIBER_UNLOADING_STATE;
}

export function trackImportErrors(ctx) {
  return ctx.on("loader/entry-init", (entry) => {
    const load = entry._import;
    const report = entry._reportImport;
    entry._import = function () {
      this[IMPORT_ERROR] = undefined;
      const id = INTERNAL.has(this.options?.name) ? null : this.options?.id;
      return runAs(id, () => load.call(this));
    };
    entry._reportImport = function (error) {
      this[IMPORT_ERROR] = error ?? new Error("the plugin did not load");
      return report.call(this, error);
    };
  });
}

function waitingFor(fiber) {
  const missing = [];
  for (const [name, meta] of Object.entries(fiber.inject ?? {})) {
    if (meta?.required === false) continue;
    if (!fiber.ctx.reflect._getImpl(name, true)) missing.push(name);
  }
  return missing;
}

function providerOf(ctx, impl) {
  return [...ctx.loader.entries()].find((entry) => entry.innerFiber?.provisions?.has(impl) || entry.outerFiber?.provisions?.has(impl)) ?? null;
}

function explain(entry, error) {
  const text = String(error?.stack ?? error ?? "");
  const service = /service "([^"]+)" has been registered/.exec(text)?.[1];
  if (!service) return text;
  const impl = entry.ctx.reflect._getImpl(service, false);
  const owner = impl && providerOf(entry.ctx, impl);
  return owner ? `the service "${service}" is already provided by the plugin "${owner.options.id}" (${owner.options.name})\n${text}` : text;
}

function describe(entry, logs, gate) {
  const { id, name } = entry.options;
  const fiber = entry.innerFiber ?? entry.outerFiber;
  if (entry.options.disabled === true) return { id, name, state: "disabled" };
  const verdict = gate?.verdict(entry);
  if (verdict && !fiber?.uid) return { id, name, state: verdict.state, reason: verdict.reason, blocked: verdict.blocked };
  if (!fiber) {
    if (entry._initTask) return { id, name, state: "loading" };
    if (entry[IMPORT_ERROR]) return { id, name, state: "failed", error: String(entry[IMPORT_ERROR]?.stack ?? entry[IMPORT_ERROR]) };
    const file = typeof name === "string" ? name.replace(/^\.\//, "") : "";
    const failure = file ? [...logs].reverse().find((log) => log.type === "error" && log.text.includes(file)) : null;
    return { id, name, state: "failed", error: failure?.text ?? "the plugin did not load" };
  }
  const state = fiberStateName(fiber);
  if (state === "failed") return { id, name, state, error: explain(entry, fiber._error) };
  if (state === "pending") return { id, name, state: "waiting", waitingFor: waitingFor(fiber) };
  return { id, name, state };
}

export const INTERNAL = new Set([new URL("./plugins-file.mjs", import.meta.url).href, import.meta.resolve("@cordisjs/hmr")]);

function undeclaredOf(entry, services, clients, commands, network) {
  const declared = entry.options[SOURCE]?.declared;
  if (!declared) return null;
  const { id } = entry.options;
  const declaredCommands = declared.commands ?? [];
  const found = {
    provides: services.filter((service) => service.plugin === id && !declared.provides.includes(service.name)).map((service) => service.name),
    client: [...new Set(clients.filter((client) => client.plugin === id && !declared.client.includes(client.window)).map((client) => client.window))],
    commands: (commands?.(id) ?? []).filter((cmd) => !declaredCommands.includes(cmd)),
    network: network?.(id) ?? [],
  };
  const listed = Object.entries(found).filter(([, names]) => names.length > 0);
  return listed.length ? Object.fromEntries(listed) : null;
}

export function pluginStatus(ctx, logs = [], { gate, usage, services, clients, unreachableClients, undeclaredCommands, undeclaredNetwork, statusExtra } = {}) {
  const report = usage?.();
  const provided = services?.() ?? [];
  const windows = clients?.() ?? [];
  const unreachable = unreachableClients?.() ?? [];
  return [...ctx.loader.entries()]
    .map((entry) => ({ internal: INTERNAL.has(entry.options.name), entry, status: describe(entry, logs, gate) }))
    .filter(({ internal, status }) => !internal || status.state !== "running")
    .map(({ internal, entry, status }) => {
      if (internal) return status;
      const extra = { kind: kindOf(entry.options), source: entry.options[SOURCE]?.source ?? "file" };
      const displayName = entry.options[SOURCE]?.displayName;
      if (displayName) extra.displayName = displayName;
      const icon = entry.options[SOURCE]?.icon;
      if (icon) extra.icon = icon;
      if (report) extra.usage = report(status.id);
      const last = gate?.report(status.id).last;
      if (last) extra.lastError = last;
      const undeclared = undeclaredOf(entry, provided, windows, undeclaredCommands, undeclaredNetwork);
      if (undeclared) extra.undeclared = undeclared;
      const blocked = [...new Set(unreachable.filter((client) => client.plugin === status.id).map((client) => client.window))];
      if (blocked.length > 0) extra.unreachableClients = blocked;
      const heldClients = restrictedEntry(entry.options) ? [...new Set((entry.options[SOURCE]?.clients ?? []).map((client) => client.window))] : [];
      if (heldClients.length > 0) extra.heldClients = heldClients;
      const declaredProvides = entry.options[SOURCE]?.provides ?? entry.options[SOURCE]?.declared?.provides ?? [];
      if (declaredProvides.length > 0) extra.provides = declaredProvides;
      const declaredReplaces = entry.options[SOURCE]?.declared?.replaces ?? (Array.isArray(entry.options.replaces) ? entry.options.replaces.filter((s) => typeof s === "string") : []);
      if (declaredReplaces.length > 0) extra.replaces = declaredReplaces;
      const declaredPermissions = entry.options[SOURCE]?.permissions ?? entry.options[SOURCE]?.declared?.permissions ?? [];
      if (declaredPermissions.length > 0) extra.permissions = declaredPermissions;
      const declaredRequires = entry.options[SOURCE]?.requires;
      if (declaredRequires && Object.keys(declaredRequires).length > 0) extra.requires = { ...declaredRequires };
      const declaredEnhances = entry.options[SOURCE]?.enhances;
      if (declaredEnhances && Object.keys(declaredEnhances).length > 0) {
        extra.enhances = gate ? gate.enhances(entry) : Object.entries(declaredEnhances).map(([id, range]) => ({ id, range, found: null, off: false, active: false }));
      }
      const replacedServices = declaredProvides
        .map((svc) => {
          const active = provided.find((item) => item.name === svc);
          if (active && active.plugin !== status.id) return { service: svc, by: active.plugin };
          return null;
        })
        .filter(Boolean);
      if (replacedServices.length > 0) extra.replacedServices = replacedServices;
      const written = Array.isArray(entry.options.disabledServices) ? entry.options.disabledServices.filter((s) => typeof s === "string") : [];
      const disabledServices = [...new Set([...written, ...replacedServices.map((item) => item.service)])];
      if (disabledServices.length > 0) extra.disabledServices = disabledServices;
      const more = statusExtra?.(status.id, status.state);
      if (more) Object.assign(extra, more);
      return { ...status, ...extra };
    });
}

export function watchStatus(ctx, logs, onChange, { delayMs = 20, tickMs = 0, tickWhen = null, gate, usage, services, clients, unreachableClients, undeclaredCommands, undeclaredNetwork, statusExtra, subscribe, merge = (list) => list, flushers = null } = {}) {
  const read = () => merge(pluginStatus(ctx, logs, { gate, usage, services, clients, unreachableClients, undeclaredCommands, undeclaredNetwork, statusExtra }));
  let last = JSON.stringify(read());
  let timer = null;
  const check = () => {
    timer = null;
    const status = read();
    const text = JSON.stringify(status);
    if (text === last) return;
    last = text;
    onChange(status);
  };
  const schedule = () => {
    timer ??= setTimeout(check, delayMs);
  };
  const flush = () => {
    if (timer === null) return false;
    clearTimeout(timer);
    check();
    return true;
  };
  flushers?.add(flush);
  const off = [ctx.on("internal/status", schedule), ctx.on("internal/plugin", schedule), ctx.on("loader/entry-init", schedule), ctx.on("plugin-base/gate", schedule), ...(subscribe?.(schedule) ?? [])];
  const tick = tickMs > 0 ? setInterval(() => (!tickWhen || tickWhen()) && schedule(), tickMs) : null;
  tick?.unref?.();
  return () => {
    flushers?.delete(flush);
    clearTimeout(timer);
    clearInterval(tick);
    off.forEach((dispose) => dispose());
  };
}
