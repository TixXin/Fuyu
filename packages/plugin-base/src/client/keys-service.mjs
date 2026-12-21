import { Service } from "cordis";
import { KeyBindingError, isReservedCombo, matchesKeyCombo, parseKeyCombo, RESERVED_KEYS } from "../keys.mjs";
import { sealService } from "./seal-service.mjs";

const SLOT = ".plugin-slot[data-plugin]";
const TYPING = 'textarea, select, [contenteditable]:not([contenteditable="false"]), input:not([type="checkbox"]):not([type="radio"]):not([type="button"]):not([type="submit"]):not([type="reset"]):not([type="range"]):not([type="color"])';

function detectMac() {
  const nav = globalThis.navigator;
  const platform = nav?.userAgentData?.platform ?? nav?.platform ?? nav?.userAgent ?? "";
  return /mac|iphone|ipad/i.test(platform);
}

const isElement = (value) => Boolean(value) && typeof value === "object" && value.nodeType === 1;

export function focusedPlugin(target, lastPress) {
  const doc = target?.ownerDocument;
  const here = isElement(target) && target !== doc?.body && target !== doc?.documentElement ? target : lastPress?.isConnected ? lastPress : null;
  return here?.closest?.(SLOT)?.getAttribute("data-plugin") ?? null;
}

function createHub(target, mac) {
  const bindings = [];
  let lastPress = null;
  const onPress = (event) => {
    lastPress = isElement(event.target) ? event.target : null;
  };
  const onKey = (event) => {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
    const owner = focusedPlugin(event.target, lastPress);
    if (!owner) return;
    const typing = isElement(event.target) && Boolean(event.target.closest?.(TYPING));
    for (const binding of [...bindings].reverse()) {
      if (binding.owner !== owner || (typing && !binding.inInputs) || !matchesKeyCombo(binding.parsed, event, mac)) continue;
      let result;
      try {
        result = binding.handler(event);
      } catch (error) {
        console.error(`[${binding.owner}] ctx.keys handler failed`, error);
      }
      if (result === false) continue;
      event.preventDefault();
      event.stopPropagation();
      return;
    }
  };
  return {
    add(binding) {
      if (bindings.length === 0 && target) {
        target.addEventListener("keydown", onKey, true);
        target.addEventListener("pointerdown", onPress, true);
      }
      bindings.push(binding);
    },
    remove(binding) {
      const index = bindings.indexOf(binding);
      if (index < 0) return;
      bindings.splice(index, 1);
      if (bindings.length > 0 || !target) return;
      target.removeEventListener("keydown", onKey, true);
      target.removeEventListener("pointerdown", onPress, true);
      lastPress = null;
    },
  };
}

const ORIGINAL = Symbol.for("cordis.original");
const KEYS_HUB = new WeakMap();

export class Keys extends Service {
  constructor(ctx, config = {}) {
    super(ctx, "keys");
    KEYS_HUB.set(this, createHub(config?.target ?? globalThis.window ?? null, typeof config?.mac === "boolean" ? config.mac : detectMac()));
    this.reserved = RESERVED_KEYS;
    sealService(this);
  }

  bind(combo, handler, options = {}) {
    const parsed = parseKeyCombo(combo);
    if (!parsed) throw new KeyBindingError("bad-combo", `ctx.keys.bind: cannot read "${String(combo)}"; write keys joined by +, such as "Mod+K" or "Shift+Enter"`);
    if (isReservedCombo(parsed)) throw new KeyBindingError("reserved", `ctx.keys.bind: "${combo}" belongs to the island (${RESERVED_KEYS.join(", ")})`);
    if (typeof handler !== "function") throw new TypeError("ctx.keys.bind needs a handler function");
    const when = options?.when ?? "focused";
    if (when !== "focused") throw new KeyBindingError("bad-options", `ctx.keys.bind: when must be "focused", not ${JSON.stringify(when)}`);
    const binding = { owner: this.ctx.fiber.name, parsed, handler, inInputs: options?.inInputs === true };
    const hub = KEYS_HUB.get(this[ORIGINAL] ?? this);
    return this.ctx.effect(() => {
      hub.add(binding);
      return () => hub.remove(binding);
    }, `ctx.keys.bind(${combo})`);
  }
}

Object.freeze(Keys.prototype);
