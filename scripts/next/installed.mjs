import { existsSync, readFileSync } from "node:fs";
import { isAbsolute, join } from "node:path";

const NAME = "com.tixxin.fuyu-next.dev";
const OURS = "@fuyu/";

export function dataFolder(env, platform) {
  if (env.FUYU_NEXT_HOME && isAbsolute(env.FUYU_NEXT_HOME)) return env.FUYU_NEXT_HOME;
  if (platform === "win32") return env.APPDATA ? join(env.APPDATA, NAME) : null;
  return env.HOME ? join(env.HOME, "Library", "Application Support", NAME) : null;
}

export function readInstalled(data, sources) {
  const roster = data ? join(data, "engine", "roster.json") : null;
  const found = new Map();
  if (!roster || !existsSync(roster)) return found;
  for (const [id, entry] of Object.entries(JSON.parse(readFileSync(roster, "utf8")).plugins ?? {})) {
    const name = id.startsWith(OURS) ? id.slice(OURS.length) : "";
    if (!/^[a-zA-Z0-9_-]+$/.test(name) || entry.off || !existsSync(join(sources, name, "Cargo.toml"))) continue;
    found.set(name, entry.developer ?? null);
  }
  return found;
}

export function followInstalled(data, sources) {
  let last = new Map();
  return () => {
    try {
      last = readInstalled(data, sources);
    } catch (error) {
      console.error("[dev:next] 读不到开发版装了哪些插件，沿用上次的 / Cannot read the installed plugins:", error.message);
    }
    return last;
  };
}
