import { Service } from "cordis";
import { sealService } from "../client/seal-service.mjs";

const ORIGINAL = Symbol.for("cordis.original");
const SETTINGS_STATE = new WeakMap();

export class PluginSettings extends Service {
  constructor(ctx, options) {
    super(ctx, "settings");
    SETTINGS_STATE.set(this, { opener: options?.open ?? null, reporter: options?.setup ?? null });
    sealService(this);
  }

  async open() {
    const { opener } = SETTINGS_STATE.get(this[ORIGINAL] ?? this);
    if (!opener) throw Object.assign(new Error("this window cannot open the settings"), { code: "not-ready" });
    await opener(this.ctx.fiber.name);
  }

  async setup(state) {
    const { reporter } = SETTINGS_STATE.get(this[ORIGINAL] ?? this);
    if (!reporter) throw Object.assign(new Error("this window cannot report the setup state"), { code: "not-ready" });
    const needed = Boolean(state && typeof state === "object" && state.needed === true);
    await reporter(this.ctx.fiber.name, needed ? { needed, hint: state.hint ?? null } : { needed });
  }
}

Object.freeze(PluginSettings.prototype);
