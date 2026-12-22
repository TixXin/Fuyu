import { randomUUID } from "node:crypto";
import { COMMAND_VIEW_LIMITS as LIMITS } from "../command-views.mjs";
import { resolveCommandViewHandoff } from "../app/host.mjs";
import { checkActionResult, checkPatch, checkView } from "./command-view-check.mjs";
import { pluginId } from "./clients.mjs";
import { runChosenBy } from "./origin.mjs";
import { entryOf } from "./owner.mjs";
import { assertMayDrive, isRestrictedCaller, pluginCallerOf } from "./service-callers.mjs";
import { serviceError } from "./services.mjs";

const TIMEOUT = Symbol("timeout");

const keyOf = (plugin, command) => `${plugin}\u0000${command}`;
const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const textOf = (value) => (typeof value === "string" ? value : "");

function needNames(params, method) {
  const plugin = params?.plugin;
  const command = params?.command;
  if (typeof plugin !== "string" || !plugin || typeof command !== "string" || !command) {
    throw serviceError("bad-params", `commands.${method} needs { plugin, command }`);
  }
  return { plugin, command };
}

function failed(error) {
  if (error?.code === "bad-view" || error?.code === "timeout") return error;
  return serviceError("failed", String(error?.message ?? error));
}

async function within(promise, ms, onTimeout) {
  let timer;
  const result = await Promise.race([promise, new Promise((resolve) => (timer = setTimeout(() => resolve(TIMEOUT), ms)))]).finally(() => clearTimeout(timer));
  if (result === TIMEOUT) {
    onTimeout?.();
    throw serviceError("timeout", `the plugin did not answer within ${ms / 1000} seconds`);
  }
  return result;
}

function itemOf(value) {
  if (!isObject(value) || typeof value.id !== "string") return null;
  return { id: value.id, section: typeof value.section === "string" ? value.section : null };
}

export class CommandViews {
  constructor({ commands }) {
    this.commands = commands;
    this.providers = new Map();
    this.handlers = new Map();
    this.open = new Map();
    this.remoteViews = new Map();
    this.openers = new Map();
    this.stoppedEpochs = new Map();
    this.prefix = `view-${randomUUID()}`;
    this.next = 0;
  }

  install(ctx) {
    const offs = [
      ctx.on("plugin-base/remote-plugin-gone", (plugin) => this.pluginGone(plugin)),
      ctx.on("plugin-base/peer-plugin-stopped", (plugin) => this.pluginGone(plugin)),
      ctx.on("plugin-base/peer-gone", () => {
        for (const plugin of new Set([...this.remoteViews.values(), ...this.openers.values()])) {
          if (isRestrictedCaller(ctx, { plugin })) this.pluginGone(plugin);
        }
      }),
    ];
    return () => offs.forEach((off) => off());
  }

  epochOf(plugin) {
    return this.stoppedEpochs.get(plugin) ?? 0;
  }

  pluginGone(plugin) {
    this.stoppedEpochs.set(plugin, this.epochOf(plugin) + 1);
    for (const [viewId, owner] of [...this.remoteViews]) if (owner === plugin) this.forget(viewId);
    for (const [viewId, opener] of [...this.openers]) if (opener === plugin) this.openers.delete(viewId);
  }

  accessorFor(caller) {
    return {
      view: (commandId, provider) => this.provide(caller, this.providers, "view", commandId, provider),
      onAction: (commandId, handler) => this.provide(caller, this.handlers, "onAction", commandId, handler),
      update: async (viewId, patch) => this.update(pluginId(caller), viewId, patch),
    };
  }

  provide(ctx, table, method, commandId, fn) {
    if (typeof commandId !== "string" || commandId.trim() === "") throw new TypeError(`ctx.commands.${method} needs a non-empty command id`);
    if (typeof fn !== "function") throw new TypeError(`ctx.commands.${method}(${commandId}) needs a function`);
    const id = entryOf(ctx)?.options?.id ?? pluginId(ctx);
    const usage = this.commands.usage;
    const run = usage ? usage.wrap(id, fn, `command ${commandId} ${method}`) : fn;
    const key = keyOf(id, commandId);
    return ctx.effect(() => {
      if (table.has(key)) throw new Error(`ctx.commands.${method}(${commandId}) is already set by ${id}`);
      const provided = { ctx, run };
      table.set(key, provided);
      return () => {
        if (table.get(key) === provided) table.delete(key);
        if (table === this.providers) this.closeWhere((view) => view.plugin === id && view.command === commandId);
      };
    }, `ctx.commands.${method}(${commandId})`);
  }

  closeWhere(match) {
    for (const [viewId, view] of [...this.open.entries()]) {
      if (!match(view)) continue;
      this.forget(viewId);
    }
  }

  forget(viewId) {
    this.open.get(viewId)?.controller.abort();
    this.open.delete(viewId);
    this.remoteViews.delete(viewId);
    this.openers.delete(viewId);
  }

  opened(viewId, caller) {
    const opener = pluginCallerOf(this.commands.ctx, caller);
    if (opener) this.openers.set(viewId, opener);
    else this.openers.delete(viewId);
  }

  taken(viewId) {
    return this.open.has(viewId) || this.remoteViews.has(viewId);
  }

  openedRemotely(viewId, plugin, caller) {
    if (this.taken(viewId)) throw serviceError("failed", `plugin ${plugin} answered with a view id that is already in use`, { plugin, viewId });
    this.remoteViews.set(viewId, plugin);
    this.opened(viewId, caller);
  }

  mayClose(viewId, owner, caller) {
    const plugin = pluginCallerOf(this.commands.ctx, caller);
    return !plugin || plugin === owner || plugin === this.openers.get(viewId);
  }

  async providerFor(plugin, command) {
    let provider = this.providers.get(keyOf(plugin, command));
    if (provider) return provider;
    const waking = this.commands.activate?.(plugin, command);
    if (waking) {
      await waking;
      provider = this.providers.get(keyOf(plugin, command));
    }
    return provider ?? null;
  }

  missing(plugin, command) {
    const declared = this.commands.rawItems().find((item) => item.pluginId === plugin && item.id === command);
    if (declared && declared.mode !== "view") {
      return serviceError("not-view", `command ${command} of plugin ${plugin} is not a view command`, { plugin, command });
    }
    return serviceError("not-found", `command ${command} of plugin ${plugin} has no view right now`, { plugin, command });
  }

  remoteOwner(viewId, plugin) {
    const remote = this.remoteViews.get(viewId);
    if (remote && remote !== plugin) throw serviceError("not-found", `view ${String(viewId)} is not open`, { viewId });
    return remote;
  }

  async view(params = {}, caller = null) {
    const { plugin, command } = needNames(params, "view");
    assertMayDrive(this.commands.ctx, caller, plugin, command);
    const remote = this.remoteOwner(params.viewId, plugin);
    if (remote) return this.forward("command.view", remote, params);
    const known = typeof params.viewId === "string" ? this.open.get(params.viewId) : null;
    if (params.viewId !== undefined && (!known || known.plugin !== plugin)) {
      throw serviceError("not-found", `view ${String(params.viewId)} is not open`, { viewId: params.viewId ?? null });
    }
    const provider = await this.providerFor(plugin, command);
    if (!provider) {
      const forwarded = this.commands.remoteView?.("command.view", plugin, params);
      if (forwarded) {
        const epoch = this.epochOf(plugin);
        const answer = await forwarded;
        if (this.epochOf(plugin) === epoch && typeof answer?.viewId === "string") this.openedRemotely(answer.viewId, plugin, caller);
        return answer;
      }
      throw this.missing(plugin, command);
    }
    known?.controller.abort();
    const viewId = known ? params.viewId : this.newId();
    const controller = new AbortController();
    const query = textOf(params.query);
    const slot = { plugin, command, controller, query, view: known?.view ?? null };
    this.open.set(viewId, slot);
    if (!known) this.opened(viewId, caller);
    const request = { command, viewId, query, ...(params.args === undefined ? {} : { args: params.args }), locale: params.locale === "en" ? "en" : "zh-CN", signal: controller.signal };
    let raw;
    const release = this.commands.using?.(plugin);
    try {
      raw = await within(Promise.resolve().then(() => provider.run(request)), LIMITS.viewTimeoutMs, () => controller.abort());
    } catch (error) {
      if (!known && this.open.get(viewId) === slot) this.forget(viewId);
      throw failed(error);
    } finally {
      release?.();
    }
    if (this.open.get(viewId) !== slot || controller.signal.aborted) {
      throw serviceError("not-found", `view ${viewId} closed or changed while the plugin was answering`, { viewId });
    }
    let view;
    try {
      view = checkView(raw);
    } catch (error) {
      if (!known) this.forget(viewId);
      throw error;
    }
    slot.view = view;
    return { viewId, view };
  }

  async action(params = {}, caller = null) {
    const { plugin, command } = needNames(params, "action");
    assertMayDrive(this.commands.ctx, caller, plugin, command);
    const remote = this.remoteOwner(params.viewId, plugin);
    if (remote) {
      const epoch = this.epochOf(remote);
      const answer = await this.forward("command.action", remote, params);
      if (answer?.push?.plugin) assertMayDrive(this.commands.ctx, { plugin: remote }, answer.push.plugin, answer.push.command);
      if (this.epochOf(remote) === epoch && typeof answer?.push?.viewId === "string") this.openedRemotely(answer.push.viewId, remote, caller);
      return answer;
    }
    const slot = this.open.get(params.viewId);
    if (!slot || slot.plugin !== plugin) throw serviceError("not-found", `view ${String(params.viewId)} is not open`, { viewId: params.viewId ?? null });
    if (typeof params.action !== "string" || !params.action) throw serviceError("bad-params", "commands.action needs an action id");
    const handler = this.handlers.get(keyOf(plugin, command));
    if (!handler) return {};
    const event = {
      command,
      viewId: params.viewId,
      action: params.action,
      item: itemOf(params.item),
      values: isObject(params.values) ? params.values : {},
      query: textOf(params.query),
    };
    let raw;
    const release = this.commands.using?.(plugin);
    try {
      raw = await within(Promise.resolve().then(() => handler.run(event)), LIMITS.actionTimeoutMs);
    } catch (error) {
      throw failed(error);
    } finally {
      release?.();
    }
    const result = checkActionResult(raw);
    if (result.push && "command" in result.push && result.push.plugin && result.push.plugin !== plugin) {
      assertMayDrive(this.commands.ctx, { plugin }, result.push.plugin, result.push.command);
      const target = this.commands.rawItems().find((item) => item.pluginId === result.push.plugin && item.id === result.push.command && item.active);
      if (!target) {
        throw serviceError("not-found", `command ${result.push.command} of plugin ${result.push.plugin} is not available`, { plugin: result.push.plugin, command: result.push.command });
      }
      if (target.mode !== "view") {
        throw serviceError("not-view", `command ${result.push.command} of plugin ${result.push.plugin} is not a view command`, { plugin: result.push.plugin, command: result.push.command });
      }
    }
    if (result.handoff && resolveCommandViewHandoff) {
      await runChosenBy(this.commands.ctx, plugin, () => resolveCommandViewHandoff(handler.ctx, result));
    }
    if (result.replace && this.open.get(params.viewId) === slot) slot.view = result.replace;
    if (result.push?.view && this.open.get(params.viewId) === slot) {
      const viewId = this.newId();
      this.open.set(viewId, { plugin, command, controller: new AbortController(), query: "", view: result.push.view });
      this.opened(viewId, caller);
      result.push.viewId = viewId;
    }
    return result;
  }

  newId() {
    let viewId;
    do viewId = `${this.prefix}-${++this.next}`;
    while (this.taken(viewId));
    return viewId;
  }

  closeView(params = {}, caller = null) {
    const viewId = params?.viewId;
    const remote = this.remoteViews.get(viewId);
    if (!this.mayClose(viewId, remote ?? this.open.get(viewId)?.plugin, caller)) return { closed: false };
    if (remote) {
      this.forget(viewId);
      this.commands.touch?.(remote);
      return this.forward("command.closeView", remote, { viewId });
    }
    const slot = this.open.get(viewId);
    if (!slot) return { closed: false };
    this.forget(viewId);
    this.commands.touch?.(slot.plugin);
    return { closed: true };
  }

  hasOpen(plugin) {
    if (!plugin) return false;
    for (const slot of this.open.values()) if (slot.plugin === plugin) return true;
    for (const remote of this.remoteViews.values()) if (remote === plugin) return true;
    return false;
  }

  forward(kind, plugin, params) {
    const forwarded = this.commands.remoteView?.(kind, plugin, params);
    if (!forwarded) throw serviceError("not-found", `view ${String(params.viewId)} is not open`, { viewId: params.viewId ?? null });
    return forwarded;
  }

  update(plugin, viewId, patch) {
    const slot = this.open.get(viewId);
    if (!slot || slot.plugin !== plugin || !slot.view) return false;
    const next = checkPatch(slot.view, patch);
    slot.view = next.view;
    this.commands.handle?.emit("viewUpdated", { viewId, patch: next.patch });
    return true;
  }
}
