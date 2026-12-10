import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";

export const LAUNCHD_LABEL = "com.tixxin.fuyu.autoland";
export const WINDOWS_TASK = "FuyuAutoland";
export const INTERVAL_MINUTES = 10;

const xml = (value) => String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

export function launchdPlist({ node, root, dir, pathEnv, home }) {
  const strings = (items) => items.map((item) => `    <string>${xml(item)}</string>`).join("\n");
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>${LAUNCHD_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
${strings([node, path.posix.join(root, "scripts", "mq", "mq.mjs"), "autoland"])}
  </array>
  <key>WorkingDirectory</key>
  <string>${xml(root)}</string>
  <key>StartInterval</key>
  <integer>${INTERVAL_MINUTES * 60}</integer>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>${xml(pathEnv)}</string>
    <key>HOME</key>
    <string>${xml(home)}</string>
  </dict>
  <key>StandardOutPath</key>
  <string>${xml(path.posix.join(dir, "autoland.out.log"))}</string>
  <key>StandardErrorPath</key>
  <string>${xml(path.posix.join(dir, "autoland.out.log"))}</string>
</dict>
</plist>
`;
}

export function windowsTaskArgs({ node, root }) {
  const command = `cmd /c cd /d "${root}" && "${node}" scripts\\mq\\mq.mjs autoland`;
  return ["/Create", "/TN", WINDOWS_TASK, "/SC", "MINUTE", "/MO", String(INTERVAL_MINUTES), "/TR", command, "/F"];
}

export function stableNode(execPath = process.execPath, exists = existsSync) {
  return ["/opt/homebrew/bin/node", "/usr/local/bin/node"].find((candidate) => execPath.includes("/Cellar/node/") && exists(candidate)) ?? execPath;
}

export function plistPath(home = os.homedir()) {
  return path.join(home, "Library", "LaunchAgents", `${LAUNCHD_LABEL}.plist`);
}

export function installSchedule({ root, dir, platform = process.platform, env = process.env, node = stableNode(), home = os.homedir(), spawn = spawnSync, uid = process.getuid?.() } = {}) {
  mkdirSync(dir, { recursive: true });
  if (platform === "win32") {
    const result = spawn("schtasks", windowsTaskArgs({ node, root }), { encoding: "utf8" });
    return result.status === 0 ? { ok: true, where: `计划任务 ${WINDOWS_TASK}` } : { ok: false, why: `${result.stderr || result.stdout}`.trim() };
  }
  if (platform !== "darwin") return { ok: false, why: `${platform} 上没有做定时安装` };
  const file = plistPath(home);
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, launchdPlist({ node, root, dir, pathEnv: env.PATH ?? "/usr/bin:/bin", home }));
  spawn("launchctl", ["bootout", `gui/${uid}/${LAUNCHD_LABEL}`], { stdio: "ignore" });
  const loaded = spawn("launchctl", ["bootstrap", `gui/${uid}`, file], { encoding: "utf8" });
  return loaded.status === 0 ? { ok: true, where: file } : { ok: false, why: `${loaded.stderr || loaded.stdout}`.trim() || `launchctl 退出码 ${loaded.status}` };
}

export function uninstallSchedule({ platform = process.platform, home = os.homedir(), spawn = spawnSync, uid = process.getuid?.() } = {}) {
  if (platform === "win32") {
    const result = spawn("schtasks", ["/Delete", "/TN", WINDOWS_TASK, "/F"], { encoding: "utf8" });
    return { ok: result.status === 0, where: `计划任务 ${WINDOWS_TASK}` };
  }
  if (platform !== "darwin") return { ok: false, why: `${platform} 上没有做定时安装` };
  spawn("launchctl", ["bootout", `gui/${uid}/${LAUNCHD_LABEL}`], { stdio: "ignore" });
  rmSync(plistPath(home), { force: true });
  return { ok: true, where: plistPath(home) };
}
