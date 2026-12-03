#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

export const VITEPRESS = "vitepress@1.6.4";
export const SOURCE = "docs/plugins";
const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const COMMANDS = ["dev", "build", "preview"];

export function siteArgs(command, rest = []) {
  if (!COMMANDS.includes(command)) throw new Error(`usage: node scripts/plugin-docs/site.mjs <${COMMANDS.join("|")}> [vitepress options]`);
  return ["dlx", VITEPRESS, command, SOURCE, ...rest];
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [command = "dev", ...rest] = process.argv.slice(2);
  let args;
  try {
    args = siteArgs(command, rest);
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exit(2);
  }
  const result = spawnSync("pnpm", args, { cwd: ROOT, stdio: "inherit", shell: process.platform === "win32" });
  process.exitCode = result.status ?? 1;
}
