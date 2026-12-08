import { Service } from "cordis";

const failure = (code, message) => Object.assign(new Error(message), { code });
const BUILTIN_PAGES = new Set(["todo", "calendar", "timer", "agent", "music", "search"]);

export class PluginIsland extends Service {
  constructor(ctx, options) {
    super(ctx, "island");
    this.control = options?.control ?? null;
  }

  async open(page) {
    if (!this.control) throw failure("not-ready", "this window cannot reach the island");
    if (page !== undefined && page !== null && (typeof page !== "string" || page === "")) throw failure("bad-params", "page must be the id of one of this plugin's island pages");
    await this.control.open(this.ctx.fiber.name, page ?? undefined);
  }

  async openBuiltin(target) {
    if (!this.control?.openBuiltin) throw failure("not-ready", "this window cannot reach the island");
    if (typeof target !== "string" || !BUILTIN_PAGES.has(target)) {
      throw failure("bad-params", "target must be one of todo, calendar, timer, agent, music, search");
    }
    await this.control.openBuiltin(this.ctx.fiber.name, target);
  }

  async collapse() {
    if (!this.control) throw failure("not-ready", "this window cannot reach the island");
    return (await this.control.collapse(this.ctx.fiber.name)) === true;
  }
}
