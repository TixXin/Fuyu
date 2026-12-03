#!/usr/bin/env node
import { realpathSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { DRY_RUN_SECONDS, dryRun } from "./run.mjs";

const USAGE = `用法：fuyu-plugin-dry-run <插件目录（带 package.json 和构建好的宿主文件）> [--seconds <秒>] [--json <文件>]

在带 --permission 的 Node 子进程里装上这个插件，跑完 apply 再等几秒，输出它的访问记录和 apply 耗时。
文件只能读插件目录和工具自己的目录，联网、子进程都被拦下，拦下的也记进访问记录。`;

export async function run(argv, io = { stdout: process.stdout, stderr: process.stderr }) {
  let parsed;
  try {
    parsed = parseArgs({ args: argv, allowPositionals: true, options: { seconds: { type: "string" }, json: { type: "string" }, help: { type: "boolean", short: "h" } } });
  } catch (error) {
    io.stderr.write(`${error instanceof Error ? error.message : String(error)}\n\n${USAGE}\n`);
    return 2;
  }
  if (parsed.values.help) {
    io.stdout.write(`${USAGE}\n`);
    return 0;
  }
  const seconds = parsed.values.seconds === undefined ? DRY_RUN_SECONDS : Number(parsed.values.seconds);
  if (parsed.positionals.length !== 1 || !Number.isFinite(seconds) || seconds < 0) {
    io.stderr.write(`${USAGE}\n`);
    return 2;
  }
  let result;
  try {
    result = await dryRun(parsed.positionals[0], { seconds });
  } catch (error) {
    io.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
    return 2;
  }
  const json = `${JSON.stringify(result, null, 2)}\n`;
  if (parsed.values.json) writeFileSync(parsed.values.json, json);
  io.stdout.write(json);
  return 0;
}

function isMain() {
  try {
    return Boolean(process.argv[1]) && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href;
  } catch {
    return false;
  }
}

if (isMain()) process.exitCode = await run(process.argv.slice(2));
