import { Service } from "cordis";
import { sealService } from "../client/seal-service.mjs";

const ORIGINAL = Symbol.for("cordis.original");
const ISLAND_CONTROL = new WeakMap();
const failure = (code, message) => Object.assign(new Error(message), { code });
const BUILTIN_PAGES = new Set(["todo", "calendar", "timer", "agent", "music", "search"]);

export class PluginIsland extends Service {
  constructor(ctx, options) {
    super(ctx, "island");
    ISLAND_CONTROL.set(this, options?.control ?? null);
    sealService(this);
  }

  async open(page) {
    const control = ISLAND_CONTROL.get(this[ORIGINAL] ?? this);
    if (!control) throw failure("not-ready", "this window cannot reach the island");
    if (page !== undefined && page !== null && (typeof page !== "string" || page === "")) throw failure("bad-params", "page must be the id of one of this plugin's island pages");
    await control.open(this.ctx.fiber.name, page ?? undefined);
  }

  async openBuiltin(target) {
    const control = ISLAND_CONTROL.get(this[ORIGINAL] ?? this);
    if (!control?.openBuiltin) throw failure("not-ready", "this window cannot reach the island");
    if (typeof target !== "string" || !BUILTIN_PAGES.has(target)) {
      throw failure("bad-params", "target must be one of todo, calendar, timer, agent, music, search");
    }
    await control.openBuiltin(this.ctx.fiber.name, target);
  }

  async collapse() {
    const control = ISLAND_CONTROL.get(this[ORIGINAL] ?? this);
    if (!control) throw failure("not-ready", "this window cannot reach the island");
    return (await control.collapse(this.ctx.fiber.name)) === true;
  }
}

Object.freeze(PluginIsland.prototype);
