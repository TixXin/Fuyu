import Include from "@cordisjs/include";
import { builtinEntries, withBuiltins } from "./builtins.mjs";
import { withTier } from "./peer.mjs";
import { withSources } from "./sources.mjs";

export default class PluginsFile extends Include {
  constructor(ctx, config) {
    super(ctx, config);
    const apply = this.root.update.bind(this.root);
    const warn = (text) => this.warn("%s", text);
    const context = { dir: this.config.dir, appVersion: this.config.appVersion ?? undefined };
    this.root.update = (entries) => {
      const tier = this.config.tier ?? "all";
      const onlyPlugin = this.config.onlyPlugin ?? null;
      const base = withBuiltins(entries, builtinEntries(this.config.builtins), warn);
      if (tier === "main") return apply(withTier(withSources(base, context), tier, onlyPlugin));
      return apply(withSources(withTier(base, tier, onlyPlugin), context));
    };
  }

  async reapply(onlyPlugin) {
    if (onlyPlugin !== undefined) this.config.onlyPlugin = onlyPlugin;
    this.cache = undefined;
    await this.refresh();
  }
}
