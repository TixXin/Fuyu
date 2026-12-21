import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { dispatchDir } from "../mq/autolandAlert.mjs";
import { stableNode } from "../mq/autolandSchedule.mjs";

export const LAUNCHD_LABEL = "com.tixxin.fuyu.contributors";
export const WINDOWS_TASK = "FuyuContributors";
export const SCHEDULE_HOUR = 4;
export const SCHEDULE_MINUTE = 30;
export const SCHEDULE_TIME = "04:30";
export const LOG_FILE_NAME = "contributors.out.log";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

const xml = (value) => String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

export function logFilePath(dir) {
  return path.posix.join(dir, LOG_FILE_NAME);
}

export function launchdPlist({ node, root, dir, pathEnv, home }) {
  const strings = (items) => items.map((item) => `    <string>${xml(item)}</string>`).join("\n");
  const outLog = logFilePath(dir);
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>${LAUNCHD_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
${strings([node, path.posix.join(root, "scripts", "build", "contributors.mjs"), "--commit"])}
  </array>
  <key>WorkingDirectory</key>
  <string>${xml(root)}</string>
  <key>StartCalendarInterval</key>
  <dict>
    <key>Hour</key>
    <integer>${SCHEDULE_HOUR}</integer>
    <key>Minute</key>
    <integer>${SCHEDULE_MINUTE}</integer>
  </dict>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>${xml(pathEnv)}</string>
    <key>HOME</key>
    <string>${xml(home)}</string>
  </dict>
  <key>StandardOutPath</key>
  <string>${xml(outLog)}</string>
  <key>StandardErrorPath</key>
  <string>${xml(outLog)}</string>
</dict>
</plist>
`;
}

export function windowsTaskArgs({ node, root, dir }) {
  const base = `cmd /c cd /d "${root}" && "${node}" scripts\\build\\contributors.mjs --commit`;
  const command = dir ? `${base} >> "${path.win32.join(dir, LOG_FILE_NAME)}" 2>&1` : base;
  return ["/Create", "/TN", WINDOWS_TASK, "/SC", "DAILY", "/ST", SCHEDULE_TIME, "/TR", command, "/F"];
}

export function plistPath(home = os.homedir()) {
  return path.join(home, "Library", "LaunchAgents", `${LAUNCHD_LABEL}.plist`);
}

export function parseScheduleArgs(argv = []) {
  let action = null;
  for (const arg of argv) {
    if (arg === "--install" || arg === "--uninstall" || arg === "--status") {
      if (action) return { error: "--install、--uninstall、--status 只能写一个" };
      action = arg.slice(2);
    } else if (arg === "-h" || arg === "--help") {
      return { action: "help" };
    } else {
      return { error: `不认识参数 ${arg}` };
    }
  }
  return { action: action ?? "help" };
}

export function scheduleUsage() {
  return [
    "Usage: pnpm contributors:schedule --install | --uninstall | --status",
    "",
    `  --install     安装每日 ${SCHEDULE_TIME} 自动更新定时任务（Mac: ${LAUNCHD_LABEL}，Windows: ${WINDOWS_TASK}）`,
    "  --uninstall   卸载定时任务",
    "  --status      查看定时任务安装状态",
  ].join("\n");
}

export function installSchedule({
  root = ROOT,
  dir = dispatchDir(),
  platform = process.platform,
  env = process.env,
  node = stableNode(),
  home = os.homedir(),
  spawn = spawnSync,
  uid = process.getuid?.(),
} = {}) {
  mkdirSync(dir, { recursive: true });
  if (platform === "win32") {
    const result = spawn("schtasks", windowsTaskArgs({ node, root, dir }), { encoding: "utf8" });
    return result.status === 0
      ? { ok: true, where: `计划任务 ${WINDOWS_TASK}` }
      : { ok: false, why: `${result.stderr || result.stdout}`.trim() };
  }
  if (platform !== "darwin") return { ok: false, why: `${platform} 上没有做定时安装` };
  const file = plistPath(home);
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, launchdPlist({ node, root, dir, pathEnv: env.PATH ?? "/usr/bin:/bin", home }));
  spawn("launchctl", ["bootout", `gui/${uid}/${LAUNCHD_LABEL}`], { stdio: "ignore" });
  const loaded = spawn("launchctl", ["bootstrap", `gui/${uid}`, file], { encoding: "utf8" });
  return loaded.status === 0
    ? { ok: true, where: file }
    : { ok: false, why: `${loaded.stderr || loaded.stdout}`.trim() || `launchctl 退出码 ${loaded.status}` };
}

export function uninstallSchedule({
  platform = process.platform,
  home = os.homedir(),
  spawn = spawnSync,
  uid = process.getuid?.(),
} = {}) {
  if (platform === "win32") {
    const result = spawn("schtasks", ["/Delete", "/TN", WINDOWS_TASK, "/F"], { encoding: "utf8" });
    return { ok: result.status === 0, where: `计划任务 ${WINDOWS_TASK}` };
  }
  if (platform !== "darwin") return { ok: false, why: `${platform} 上没有做定时安装` };
  spawn("launchctl", ["bootout", `gui/${uid}/${LAUNCHD_LABEL}`], { stdio: "ignore" });
  rmSync(plistPath(home), { force: true });
  return { ok: true, where: plistPath(home) };
}

export function scheduleStatus({
  dir = dispatchDir(),
  platform = process.platform,
  home = os.homedir(),
  exists = existsSync,
  spawn = spawnSync,
  uid = process.getuid?.(),
} = {}) {
  const log = path.join(dir, LOG_FILE_NAME);
  if (platform === "win32") {
    const res = spawn("schtasks", ["/Query", "/TN", WINDOWS_TASK, "/FO", "LIST"], { encoding: "utf8" });
    const installed = res.status === 0;
    return { installed, loaded: installed, where: `计划任务 ${WINDOWS_TASK}`, schedule: `每天 ${SCHEDULE_TIME}`, log };
  }
  if (platform !== "darwin") {
    return { installed: false, loaded: false, where: platform, schedule: `每天 ${SCHEDULE_TIME}`, log, why: `${platform} 上没有做定时安装` };
  }
  const file = plistPath(home);
  const installed = exists(file);
  const query = spawn("launchctl", ["print", `gui/${uid}/${LAUNCHD_LABEL}`], { encoding: "utf8" });
  const loaded = query.status === 0;
  return { installed, loaded, where: file, schedule: `每天 ${SCHEDULE_TIME}`, log };
}

export function runScheduleCli(argv = [], deps = {}) {
  const parsed = parseScheduleArgs(argv);
  const log = deps.log ?? console.log;
  const error = deps.error ?? console.error;
  if (parsed.error) {
    error(`[contributors:schedule] ${parsed.error}`);
    error(scheduleUsage());
    return 1;
  }
  if (parsed.action === "help") {
    log(scheduleUsage());
    return 0;
  }
  const dir = dispatchDir(deps.env ?? process.env);
  if (parsed.action === "install") {
    const res = installSchedule({ ...deps, dir });
    if (!res.ok) {
      error(`[contributors:schedule] 安装失败：${res.why}`);
      return 1;
    }
    log(`[contributors:schedule] 已安装（每天 ${SCHEDULE_TIME}）：${res.where}`);
    log(`[contributors:schedule] 日志：${path.join(dir, LOG_FILE_NAME)}`);
    return 0;
  }
  if (parsed.action === "uninstall") {
    const res = uninstallSchedule(deps);
    if (!res.ok) {
      error(`[contributors:schedule] 卸载失败：${res.why ?? res.where}`);
      return 1;
    }
    log(`[contributors:schedule] 已卸载：${res.where}`);
    return 0;
  }
  const status = scheduleStatus({ ...deps, dir });
  if (status.why) {
    log(`[contributors:schedule] 未安装（${status.why}）`);
    return 0;
  }
  const state = status.installed
    ? (status.loaded ? "已安装且已加载" : "已写入配置，未加载")
    : "未安装";
  log(`[contributors:schedule] 状态：${state}`);
  log(`  位置：${status.where}`);
  log(`  频率：${status.schedule}`);
  log(`  日志：${status.log}`);
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = runScheduleCli(process.argv.slice(2));
}
