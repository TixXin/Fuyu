import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { setTimeout as pause } from "node:timers/promises";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { tagOf } from "../release/next/plan.mjs";
import { readerFor } from "./memory-read.mjs";
import { baselineAt, chooseProcess, compareReading, readingText, STATES, trendOf, trendText, withBaseline } from "./memory-report.mjs";

const ROOT = resolve(import.meta.dirname, "..", "..");
const BASELINE = join(import.meta.dirname, "memory-baseline.json");
const WATCH_SECONDS = 30;
const EXIT_WORSE = 1;
const EXIT_UNABLE = 2;

const HELP = `pnpm next:memory [--state <状态>] [--compare] [--save] [--watch <分钟>]

  量正在跑的 Fuyu Next 占多少内存，只读，不启动也不结束任何进程。
  --pid <n>        量指定的那一份；不写就找安装版，没有再找开发版
  --host <ssh 名>  量远处的 Windows
  --state <状态>   ${Object.entries(STATES).map(([name, label]) => `${name} ${label}`).join("，")}
  --heap           Mac：另用 vmmap 算堆里有多少空洞，多等几秒
  --compare        和基线、目标线比，超了退出码是 1；没有基线可比是 2
  --save           写进 scripts/next/memory-baseline.json
  --commit <提交>  存基线时记哪个提交；不写时安装版按版本标签找，开发版记当前提交
  --note <说明>    存基线时附一句话
  --watch <分钟>   每 ${WATCH_SECONDS} 秒量一次，最后给每小时涨多少；按 Ctrl+C 提前结束
  --json           输出 JSON`;

export function optionsFrom(args) {
  const { values } = parseArgs({
    args,
    options: {
      pid: { type: "string" }, host: { type: "string" }, state: { type: "string" }, commit: { type: "string" }, note: { type: "string" }, watch: { type: "string" },
      compare: { type: "boolean" }, save: { type: "boolean" }, heap: { type: "boolean" }, json: { type: "boolean" }, help: { type: "boolean", short: "h" },
    },
  });
  if (values.pid !== undefined && !/^[1-9]\d*$/.test(values.pid)) throw new Error("--pid 要写进程号");
  if (values.host !== undefined && !/^[\w.@][\w.@-]*$/.test(values.host)) throw new Error("--host 要写 ssh 能连的名字");
  if (values.state !== undefined && !Object.hasOwn(STATES, values.state)) throw new Error(`--state 只认 ${Object.keys(STATES).join("、")}`);
  if ((values.save || values.compare) && !values.state) throw new Error("--save 和 --compare 要写明 --state");
  if (values.watch !== undefined && !(Number(values.watch) > 0)) throw new Error("--watch 要写分钟数");
  if (values.watch !== undefined && (values.save || values.compare)) throw new Error("--watch 不能和 --save、--compare 一起用");
  return { ...values, pid: values.pid === undefined ? null : Number(values.pid), watch: values.watch === undefined ? null : Number(values.watch) };
}

function git(...args) {
  const { status, stdout } = spawnSync("git", args, { cwd: ROOT, encoding: "utf8" });
  return status === 0 ? stdout.trim() : null;
}

function commitOf(options, { build, version }) {
  if (options.commit) return options.commit;
  if (build === "dev") return options.host ? null : git("rev-parse", "--short=10", "HEAD");
  return version ? git("rev-parse", "--short=10", `${tagOf(version)}^{commit}`) : null;
}

function describe({ pid, path, build }) {
  return `  ${pid}  ${build === "dev" ? "开发版" : "安装版"}  ${path}`;
}

async function find(reader, wanted) {
  const picked = chooseProcess(await reader.list(), wanted);
  if (picked.main) return picked;
  if (wanted !== null) throw new Error(`进程 ${wanted} 不是正在跑的 Fuyu Next 主进程${picked.mains.length ? `，现在有：\n${picked.mains.map(describe).join("\n")}` : ""}`);
  if (!picked.mains.length) throw new Error("没有正在跑的 Fuyu Next");
  throw new Error(`有 ${picked.mains.length} 份在跑，用 --pid 选一份：\n${picked.mains.map(describe).join("\n")}`);
}

async function watch(reader, picked, { minutes, platform, json }) {
  const started = Date.now();
  const samples = [];
  const stop = new AbortController();
  const interrupt = () => stop.abort();
  process.once("SIGINT", interrupt);
  let current = picked;
  let ended = "";
  while (!stop.signal.aborted) {
    try {
      if (samples.length) current = await find(reader, picked.main.pid);
      const { totalMb, byKind, threads } = await reader.sample(current);
      const sample = { seconds: Math.round((Date.now() - started) / 1000), totalMb, byKind, threads };
      samples.push(sample);
      if (!json) console.log(`${String(Math.floor(sample.seconds / 60)).padStart(3)}:${String(sample.seconds % 60).padStart(2, "0")}  ${totalMb} MB  线程 ${threads}`);
    } catch (error) {
      if (!samples.length) throw error;
      if (!stop.signal.aborted) ended = error.message;
      break;
    }
    const next = started + samples.length * WATCH_SECONDS * 1000;
    if (next - started > minutes * 60_000) break;
    await pause(Math.max(0, next - Date.now()), undefined, { signal: stop.signal }).catch(() => {});
  }
  process.removeListener("SIGINT", interrupt);
  const trend = trendOf(samples);
  if (json) console.log(JSON.stringify({ platform, build: picked.main.build, samples, trend, ended }, null, 2));
  else console.log(`${ended ? `提前停了：${ended}\n` : ""}${trend ? trendText(trend, platform) : "一次都没量到"}`);
}

function report(reading, options) {
  const baseline = JSON.parse(readFileSync(BASELINE, "utf8"));
  const entry = baselineAt(baseline, reading);
  const compared = options.compare ? compareReading(reading, entry) : null;
  const commit = options.save ? commitOf(options, reading) : null;
  if (options.save) writeFileSync(BASELINE, `${JSON.stringify(withBaseline(baseline, reading, { commit, note: options.note }), null, 2)}\n`);
  if (options.json) console.log(JSON.stringify(compared ? { ...reading, compared } : reading, null, 2));
  else {
    console.log(readingText(reading));
    if (compared) {
      const verdict = compared.problems.length ? compared.problems : [compared.hasBaseline ? `没超：基线 ${entry.totalMb} MB（${entry.date}），现在 ${reading.totalMb} MB` : "没超目标线"];
      console.log(["", ...verdict, ...(compared.grown.length ? ["涨了的：", ...compared.grown.map((line) => `  ${line}`)] : [])].join("\n"));
      if (!compared.hasBaseline) console.log("这个平台、构建和状态还没有基线，先用 --save 存一份。");
    }
    if (options.save) console.log(`\n基线已写好${entry ? `，原来是 ${entry.totalMb} MB（${entry.date}）` : ""}${commit ? "" : "；没找到对应的提交，可以用 --commit 补上"}`);
  }
  if (compared?.problems.length) process.exitCode = EXIT_WORSE;
  else if (compared && !compared.hasBaseline) process.exitCode = EXIT_UNABLE;
}

async function main(args) {
  const options = optionsFrom(args);
  if (options.help) return console.log(HELP);
  const platform = options.host || process.platform === "win32" ? "windows" : "mac";
  if (platform === "mac" && process.platform !== "darwin") throw new Error("只能量 Mac 和 Windows");
  const reader = readerFor({ platform, host: options.host });
  const picked = await find(reader, options.pid);
  if (picked.others.length && !options.json) console.log(`另外还在跑（没量）：\n${picked.others.map(describe).join("\n")}\n`);
  if (options.watch !== null) return watch(reader, picked, { minutes: options.watch, platform, json: options.json });
  const measured = await reader.read(picked, { heap: options.heap });
  return report({ platform, build: picked.main.build, state: options.state ?? null, date: new Date().toLocaleDateString("sv-SE"), ...measured }, options);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((error) => {
    console.error(`[next:memory] ${error.message}`);
    process.exitCode = EXIT_UNABLE;
  });
}
