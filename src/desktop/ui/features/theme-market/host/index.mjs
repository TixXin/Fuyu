import { appearanceV1 } from "@fuyu/plugin-services";
import { appearanceFile, readAppearance, reportedAppearance, writeAppearance } from "./appearance.mjs";

export const name = "theme-market";

export function apply(ctx) {
  const file = appearanceFile(ctx.dataDir);
  const logger = ctx.logger("theme-market");
  let current = readAppearance(file);

  const provider = ctx.services.provide(appearanceV1, {
    get: () => current,
    report: (params, caller) => {
      const next = reportedAppearance(current, params, caller, Date.now());
      if (next === current) return current;
      const changed = next.jellyfishStyle !== current.jellyfishStyle;
      current = next;
      try {
        writeAppearance(file, current);
      } catch (error) {
        logger.warn(`could not save the island look to ${file}: ${error?.message ?? error}`);
      }
      if (changed) provider.emit("changed", current);
      return current;
    },
  });
}
