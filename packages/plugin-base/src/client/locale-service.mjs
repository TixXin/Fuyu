import { Service } from "cordis";
import { createLocaleStore } from "../locale.mjs";
import { sealService } from "./seal-service.mjs";

const ORIGINAL = Symbol.for("cordis.original");
const LOCALE_STORE = new WeakMap();

export class PluginLocale extends Service {
  constructor(ctx, store) {
    super(ctx, "locale");
    LOCALE_STORE.set(this, store ?? createLocaleStore());
    sealService(this);
  }

  get current() {
    return LOCALE_STORE.get(this[ORIGINAL] ?? this).current();
  }

  onChange(listener) {
    if (typeof listener !== "function") throw new TypeError("ctx.locale.onChange requires a listener function");
    const store = LOCALE_STORE.get(this[ORIGINAL] ?? this);
    return this.ctx.effect(() => store.onChange(listener), "ctx.locale.onChange");
  }

  pick(map) {
    return LOCALE_STORE.get(this[ORIGINAL] ?? this).pick(map);
  }
}

Object.freeze(PluginLocale.prototype);
