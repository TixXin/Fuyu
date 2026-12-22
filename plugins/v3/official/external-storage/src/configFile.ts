import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { normalizeConfig, type ExternalStorageConfig } from "./config.ts";

const CONFIG_FILE = "config.json";

export function readConfig(dir: string): ExternalStorageConfig {
  const file = join(dir, CONFIG_FILE);
  try {
    return existsSync(file) ? normalizeConfig(JSON.parse(readFileSync(file, "utf8"))) : normalizeConfig(null);
  } catch {
    return normalizeConfig(null);
  }
}

let writeSeq = 0;

export function saveConfig(dir: string, config: ExternalStorageConfig): void {
  mkdirSync(dir, { recursive: true });
  const file = join(dir, CONFIG_FILE);
  const temp = `${file}.${Date.now()}.${++writeSeq}.tmp`;
  try {
    writeFileSync(temp, `${JSON.stringify(config, null, 2)}\n`, "utf8");
    renameSync(temp, file);
  } catch (error) {
    try {
      rmSync(temp, { force: true });
    } catch {
      void 0;
    }
    throw error;
  }
}
