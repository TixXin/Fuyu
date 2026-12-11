import { Service } from "cordis";

export class Slots extends Service {
  constructor(ctx, config) {
    super(ctx, "slots");
    const options = config && typeof config === "object" && "registry" in config;
    this.registry = options ? config.registry : config;
    this.experimental = options && Array.isArray(config.experimental) ? [...config.experimental] : [];
    this.permissions = options && Array.isArray(config.permissions) ? [...config.permissions] : [];
  }

  add(name, item) {
    const owner = this.ctx.fiber.name;
    return this.ctx.effect(() => this.registry.add(name, item, owner, { external: true, experimental: this.experimental, permissions: this.permissions }), `ctx.slots.add(${name})`);
  }
}
