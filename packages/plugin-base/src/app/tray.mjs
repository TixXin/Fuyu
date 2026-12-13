import { VIEW_PROTOCOL_VERSION, adaptViewForSurface, validateViewDocument } from "@fuyu/plugin-view";
import { pluginId } from "../host/clients.mjs";
import { entryOf, installInjectableAccessor } from "../host/owner.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";
import { displayNameOf } from "./activities.mjs";

export const TRAY_CARD_SLOT = "tray-menu.card/v1";
export const TRAY_CARD_DEBOUNCE_MS = 1000;
const RUST = { set: "pluginKernel.trayCardSet", clear: "pluginKernel.trayCardClear" };
const KINDS = ["status", "list", "controls"];
const TONES = ["neutral", "accent", "success", "warning", "danger"];

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const fail = (message) => serviceError("bad-params", `tray.card: ${message}`);

function collectCommandDispatches(node, out) {
  if (!isObject(node)) return;
  if (isObject(node.dispatch) && node.dispatch.kind === "command" && typeof node.dispatch.command === "string") {
    out.push(node.dispatch.command);
  }
  for (const value of Object.values(node)) {
    if (Array.isArray(value)) {
      for (const entry of value) collectCommandDispatches(entry, out);
    } else if (isObject(value)) {
      collectCommandDispatches(value, out);
    }
  }
}

export function isViewDocumentCard(card) {
  return isObject(card) && card.protocol === VIEW_PROTOCOL_VERSION && isObject(card.block);
}

export function viewCardBody(card, declared = null, locale = "zh-CN") {
  const checked = validateViewDocument(card);
  if (!checked.ok) {
    const first = checked.errors[0];
    throw fail(`${first?.path ?? "card"}: ${first?.message ?? "invalid fuyu-view/v1 document"}`);
  }
  const commands = [];
  collectCommandDispatches(card, commands);
  for (const command of commands) {
    if (declared && !declared.commands?.includes(command)) {
      throw fail(`command ${JSON.stringify(command)} is not under fuyu.commands in package.json`);
    }
  }
  return adaptViewForSurface(card, "tray", { locale }).view;
}

function text(value, path, { required = false } = {}) {
  if (value === undefined || value === null) {
    if (required) throw fail(`${path} is required`);
    return undefined;
  }
  if (typeof value !== "string") throw fail(`${path} must be a string`);
  if (required && value.trim() === "") throw fail(`${path} must not be empty`);
  return value;
}

function optionals(fields) {
  return Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== undefined));
}

function commandOf(value, path, declared) {
  const command = text(value, path, { required: true });
  if (declared && !declared.commands?.includes(command)) throw fail(`${path} names the command ${JSON.stringify(command)}, which is not under fuyu.commands in package.json`);
  return command;
}

function actionOf(action, path, declared) {
  if (action === undefined || action === null) return undefined;
  if (!isObject(action)) throw fail(`${path} must be an object with a command and a label`);
  if (action.command === undefined && action.method !== undefined) return undefined;
  return { command: commandOf(action.command, `${path}.command`, declared), label: text(action.label, `${path}.label`, { required: true }) };
}

export function cardBody(card, declared = null) {
  if (!isObject(card) || !KINDS.includes(card.kind)) throw fail(`card.kind must be one of ${KINDS.join(", ")}`);
  const title = text(card.title, "card.title");
  if (card.kind === "status") {
    const tone = card.tone ?? undefined;
    if (tone !== undefined && !TONES.includes(tone)) throw fail(`card.tone must be one of ${TONES.join(", ")}`);
    return optionals({ kind: "status", title, value: text(card.value, "card.value", { required: true }), caption: text(card.caption, "card.caption"), tone });
  }
  if (card.kind === "list") {
    if (!Array.isArray(card.items)) throw fail("card.items must be an array");
    const items = card.items.map((item, at) => {
      if (!isObject(item)) throw fail(`card.items[${at}] must be an object`);
      const path = `card.items[${at}]`;
      return optionals({ id: text(item.id, `${path}.id`, { required: true }), title: text(item.title, `${path}.title`, { required: true }), caption: text(item.caption, `${path}.caption`), action: actionOf(item.action, `${path}.action`, declared) });
    });
    return optionals({ kind: "list", title, items });
  }
  if (!Array.isArray(card.controls)) throw fail("card.controls must be an array");
  const controls = card.controls
    .filter((control) => isObject(control) && control.kind === "button" && !(control.command === undefined && control.method !== undefined))
    .map((control, at) => {
      const path = `card.controls[${at}]`;
      return { id: text(control.id, `${path}.id`, { required: true }), label: text(control.label, `${path}.label`, { required: true }), command: commandOf(control.command, `${path}.command`, declared) };
    });
  if (controls.length === 0) throw fail("card.controls needs at least one button; the tray card shows buttons only");
  return optionals({ kind: "controls", title, controls });
}

export class PluginTrayCards {
  constructor({ usage = null, debounceMs = TRAY_CARD_DEBOUNCE_MS, now = Date.now } = {}) {
    this.rpc = null;
    this.usage = usage;
    this.debounceMs = debounceMs;
    this.now = now;
    this.state = new Map();
  }

  attach(rpc) {
    this.rpc = rpc;
  }

  install(ctx) {
    const cards = this;
    const unaccess = installInjectableAccessor(ctx, "tray", function () {
      const caller = this;
      return Object.freeze({
        card: Object.freeze({
          set: async (card) => cards.set(caller, card),
          clear: async () => cards.clear(caller),
        }),
      });
    });
    return () => void unaccess();
  }

  stateOf(caller) {
    const plugin = pluginId(caller);
    if (typeof plugin !== "string" || plugin === "") throw fail("needs the id of the calling plugin");
    let state = this.state.get(plugin);
    if (!state) {
      state = { plugin, sentAt: -Infinity, sent: null, pending: null, timer: null, watched: false, caller };
      this.state.set(plugin, state);
    }
    state.caller = caller;
    if (!state.watched && caller.fiber) {
      state.watched = true;
      caller.effect(() => () => void this.release(state), "tray.card");
    }
    return state;
  }

  release(state) {
    clearTimeout(state.timer);
    this.state.delete(state.plugin);
    return this.ask("clear", { plugin: state.plugin }).catch(() => {});
  }

  declaredOf(caller) {
    return entryOf(caller)?.options?.[SOURCE]?.declared ?? null;
  }

  async set(caller, card) {
    const declared = this.declaredOf(caller);
    if (declared && !declared.slots?.includes(TRAY_CARD_SLOT)) throw serviceError("no-slot", `tray.card: add "${TRAY_CARD_SLOT}" to fuyu.slots in package.json`);
    const body = isViewDocumentCard(card) ? viewCardBody(card, declared) : cardBody(card, declared);
    const state = this.stateOf(caller);
    const key = JSON.stringify(body);
    if (key === state.sent && state.pending === null) return { sent: false };
    state.pending = body;
    const wait = state.sentAt + this.debounceMs - this.now();
    if (wait <= 0) return this.flush(state);
    if (state.timer === null) {
      state.timer = setTimeout(() => {
        state.timer = null;
        this.flush(state).catch((error) => state.caller.logger("tray.card").error(error));
      }, wait);
      state.timer.unref?.();
    }
    return { sent: false, queued: true };
  }

  async flush(state) {
    const body = state.pending;
    if (body === null) return { sent: false };
    state.pending = null;
    clearTimeout(state.timer);
    state.timer = null;
    state.sentAt = this.now();
    const key = JSON.stringify(body);
    if (key === state.sent) return { sent: false };
    await this.ask("set", { plugin: state.plugin, name: displayNameOf(state.caller) ?? state.plugin, card: body });
    state.sent = key;
    return { sent: true };
  }

  async clear(caller) {
    const state = this.stateOf(caller);
    clearTimeout(state.timer);
    state.timer = null;
    state.pending = null;
    state.sent = null;
    state.sentAt = -Infinity;
    return this.ask("clear", { plugin: state.plugin });
  }

  async ask(method, params) {
    if (!this.rpc) throw serviceError("not-ready", `tray.card: the island is not connected`);
    try {
      return await this.rpc.call(RUST[method], params);
    } catch (error) {
      const code = typeof error?.code === "string" && error.code ? error.code : "failed";
      throw serviceError(code, `tray.card: ${String(error?.message ?? error)}`);
    }
  }
}
