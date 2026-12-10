import { appendFileSync, existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { listEvents, listLeases, listRuns, listTasks, openDb } from "./db.mjs";
import { reapStaleLeases } from "./lease.mjs";
import { chooseModelPool, readAgyUsage } from "./runner.mjs";
import { runSchedulerTick, syncRepoTasks } from "./scheduler.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const DEFAULT_DB = path.join(ROOT, "src", "desktop", "tauri", "target", "orchestrator", "state.db");
const DEFAULT_LOG = path.join(ROOT, "src", "desktop", "tauri", "target", "orchestrator", "dry-run.ndjson");

function parseArgs(argv) {
  const options = {
    command: argv[0] ?? "status",
    dryRun: true,
    once: false,
    hours: 1,
    intervalSec: 60,
    slots: 2,
    host: "winrel",
    platforms: ["any", "win"],
    allowRealDevice: false,
    allowEmptyOverlap: true,
    db: DEFAULT_DB,
    log: DEFAULT_LOG,
    stopFile: null,
  };
  for (let i = 1; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--dry-run") options.dryRun = true;
    else if (arg === "--execute") options.dryRun = false;
    else if (arg === "--once") options.once = true;
    else if (arg === "--allow-real-device") options.allowRealDevice = true;
    else if (arg === "--strict-empty-scope") options.allowEmptyOverlap = false;
    else if (arg === "--hours") options.hours = Number(argv[++i]);
    else if (arg === "--interval-sec") options.intervalSec = Number(argv[++i]);
    else if (arg === "--slots") options.slots = Math.max(1, Number(argv[++i]));
    else if (arg === "--host") options.host = argv[++i];
    else if (arg === "--platforms") options.platforms = argv[++i].split(",").map((s) => s.trim()).filter(Boolean);
    else if (arg === "--db") options.db = path.resolve(argv[++i]);
    else if (arg === "--log") options.log = path.resolve(argv[++i]);
    else if (arg === "--stop-file") options.stopFile = path.resolve(argv[++i]);
    else if (arg === "--help" || arg === "-h") options.command = "help";
  }
  return options;
}

function usageHelp() {
  console.log([
    "用法：node scripts/orchestrator/cli.mjs <sync|usage|status|reap|run> [选项]",
    "",
    "子命令：",
    "  sync    从 docs/tasks/ 同步任务到 SQLite",
    "  usage   查询 agy usage --json 双池额度并显示路由决策",
    "  status  显示各状态任务统计、活跃租约与最近事件",
    "  reap    回收已过期或进程崩溃的租约",
    "  run     启动调度循环（默认 --dry-run；需显式 --execute 才会拉起 agy）",
    "",
    "run 选项：",
    "  --dry-run                干跑：只选任务、记日志、不起 agy、不碰 git（默认）",
    "  --once                   只跑一轮即退出",
    "  --hours <小时>           连续运行时长，默认 1",
    "  --interval-sec <秒>      轮询间隔，默认 60",
    "  --slots <数量>           并发槽位数，默认 2",
    "  --host <机器名>          默认 winrel",
    "  --platforms <列表>       逗号分隔，默认 any,win",
    "  --db <路径>              SQLite 状态库路径",
    "  --log <路径>             NDJSON 日志文件路径",
    "  --stop-file <路径>       出现该文件时优雅停止",
  ].join("\n"));
}

function sleepInterruptible(ms, stopFile) {
  return new Promise((resolve) => {
    const deadline = Date.now() + ms;
    const step = () => {
      if ((stopFile && existsSync(stopFile)) || Date.now() >= deadline) {
        resolve();
        return;
      }
      setTimeout(step, Math.min(1000, Math.max(10, deadline - Date.now())));
    };
    step();
  });
}

function appendLog(logPath, entry) {
  mkdirSync(path.dirname(logPath), { recursive: true });
  appendFileSync(logPath, `${JSON.stringify(entry)}\n`, "utf8");
}

function summarizeDryRun(ticks) {
  const taskCounts = new Map();
  const skipReasons = new Map();
  let pausedTicks = 0;
  for (const tick of ticks) {
    if (!tick.poolChoice.allowed) pausedTicks += 1;
    for (const item of tick.dispatched) {
      taskCounts.set(item.taskId, (taskCounts.get(item.taskId) ?? 0) + 1);
    }
    for (const item of tick.skipped) {
      skipReasons.set(item.reason, (skipReasons.get(item.reason) ?? 0) + 1);
    }
  }
  return {
    ticks: ticks.length,
    pausedTicks,
    dispatchedTasks: [...taskCounts.entries()].sort((a, b) => b[1] - a[1]),
    skipReasons: [...skipReasons.entries()].sort((a, b) => b[1] - a[1]),
  };
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.command === "help") {
    usageHelp();
    return;
  }
  if (opts.command === "usage") {
    const usage = readAgyUsage();
    const choice = chooseModelPool(usage);
    console.log(JSON.stringify({ usage, choice }, null, 2));
    return;
  }

  const db = openDb(opts.db);
  try {
    if (opts.command === "sync") {
      const result = syncRepoTasks(db, ROOT);
      console.log(JSON.stringify({ db: opts.db, ...result }, null, 2));
      return;
    }
    if (opts.command === "reap") {
      const reaped = reapStaleLeases(db);
      console.log(JSON.stringify({ reaped }, null, 2));
      return;
    }
    if (opts.command === "status") {
      const tasks = listTasks(db);
      const counts = {};
      for (const task of tasks) counts[task.state] = (counts[task.state] ?? 0) + 1;
      console.log(
        JSON.stringify(
          {
            db: opts.db,
            counts,
            leases: listLeases(db),
            recentRuns: listRuns(db, { limit: 10 }),
            recentEvents: listEvents(db, { limit: 10 }),
          },
          null,
          2,
        ),
      );
      return;
    }
    if (opts.command === "run") {
      const slots = Array.from({ length: opts.slots }, (_, idx) => `wt-${idx + 1}`);
      const startedAt = Date.now();
      const deadline = opts.once ? startedAt : startedAt + opts.hours * 3600_000;
      const ticks = [];
      let round = 0;
      do {
        if (opts.stopFile && existsSync(opts.stopFile)) break;
        round += 1;
        const result = await runSchedulerTick(db, {
          root: ROOT,
          host: opts.host,
          slots,
          allowedPlatforms: opts.platforms,
          allowRealDevice: opts.allowRealDevice,
          dryRun: opts.dryRun,
          allowEmptyOverlap: opts.allowEmptyOverlap,
        });
        ticks.push(result);
        const line = {
          round,
          at: new Date(result.now).toISOString(),
          dryRun: opts.dryRun,
          pool: result.poolChoice,
          usage: result.usage.pools,
          reaped: result.reaped.length,
          dispatched: result.dispatched.map((item) => ({
            taskId: item.taskId,
            title: item.title,
            slot: item.slot,
            pool: item.pool,
          })),
          skippedCount: result.skipped.length,
          skippedSample: result.skipped.slice(0, 8),
        };
        appendLog(opts.log, line);
        console.log(
          `[orchestrator] #${round} ${line.at} pool=${result.poolChoice.allowed ? result.poolChoice.pool : "PAUSED"} dispatched=${line.dispatched.map((d) => `${d.taskId}@${d.slot}`).join(",") || "none"} skipped=${line.skippedCount}`,
        );
        if (opts.once || Date.now() >= deadline) break;
        await sleepInterruptible(opts.intervalSec * 1000, opts.stopFile);
      } while (Date.now() < deadline);

      const summary = summarizeDryRun(ticks);
      appendLog(opts.log, { summary, finishedAt: new Date().toISOString() });
      console.log(JSON.stringify(summary, null, 2));
      return;
    }
    usageHelp();
    process.exitCode = 1;
  } finally {
    db.close();
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(error?.stack ?? String(error));
    process.exitCode = 1;
  });
}
