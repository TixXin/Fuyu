import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { openOwnFile, storedObject, type LoadedFile } from "../../../../../packages/own-data-file/src/index.mjs";
import { configFromStored, initialConfig, type WeatherConfig } from "./config.ts";
import { currentLocale } from "./locale.ts";

const CONFIG_FILE = "config.json";

export function openConfig(ctx: Context, back: (config: WeatherConfig) => void) {
  const configOf = ({ value, fresh }: LoadedFile<WeatherConfig>) => value ?? (fresh ? initialConfig(null, currentLocale() === "zh-CN") : configFromStored(null));
  const file = openOwnFile<WeatherConfig>(join(ctx.dataDir, CONFIG_FILE), {
    parse: (raw) => configFromStored(storedObject(raw, "cities")),
    locale: currentLocale,
    every: (run, ms) => ctx.setInterval(run, ms),
    back: (loaded) => back(configOf(loaded)),
  });
  return { config: configOf(file.load()), edit: file.editing(ctx.clients), save: file.save, waiting: file.waiting };
}
