import type { Context } from "@fuyu/plugin-base";
import { symbolSource } from "./symbols.ts";

export const name = "{{name}}";

export function apply(ctx: Context) {
  ctx.inject(["search.sources"], (inner) => {
    inner.searchSources.register(symbolSource());
  });
}
