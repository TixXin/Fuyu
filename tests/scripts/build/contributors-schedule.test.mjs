import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fetchGroupMembers } from "../../../scripts/build/contributorsFetch.mjs";
import {
  installSchedule,
  LAUNCHD_LABEL,
  launchdPlist,
  parseScheduleArgs,
  plistPath,
  runScheduleCli,
  scheduleStatus,
  uninstallSchedule,
  WINDOWS_TASK,
  windowsTaskArgs,
} from "../../../scripts/build/contributorsSchedule.mjs";

test("contributors schedule generates launchd plist and schtasks args for daily 04:30 updates", () => {
  const plist = launchdPlist({
    node: "/opt/homebrew/bin/node",
    root: "/work/Fuyu",
    dir: "/Users/u/.fuyu-dispatch",
    pathEnv: "/opt/homebrew/bin:/usr/bin:/bin",
    home: "/Users/u",
  });
  assert.match(plist, new RegExp(`<string>${LAUNCHD_LABEL}</string>`));
  assert.match(
    plist,
    /<string>\/opt\/homebrew\/bin\/node<\/string>\s*<string>\/work\/Fuyu\/scripts\/build\/contributors\.mjs<\/string>\s*<string>--commit<\/string>/,
  );
  assert.match(plist, /<key>WorkingDirectory<\/key>\s*<string>\/work\/Fuyu<\/string>/);
  assert.match(plist, /<key>StartCalendarInterval<\/key>\s*<dict>\s*<key>Hour<\/key>\s*<integer>4<\/integer>\s*<key>Minute<\/key>\s*<integer>30<\/integer>\s*<\/dict>/);
  assert.match(plist, /<key>StandardOutPath<\/key>\s*<string>\/Users\/u\/\.fuyu-dispatch\/contributors\.out\.log<\/string>/);
  assert.match(plist, /<key>StandardErrorPath<\/key>\s*<string>\/Users\/u\/\.fuyu-dispatch\/contributors\.out\.log<\/string>/);

  const args = windowsTaskArgs({ node: "C:\\node\\node.exe", root: "C:\\Fuyu", dir: "C:\\Users\\u\\.fuyu-dispatch" });
  assert.deepEqual(args.slice(0, 7), ["/Create", "/TN", WINDOWS_TASK, "/SC", "DAILY", "/ST", "04:30"]);
  assert.equal(args[7], "/TR");
  assert.match(args[8], /cd \/d "C:\\Fuyu" && "C:\\node\\node\.exe" scripts\\build\\contributors\.mjs --commit/);
  assert.match(args[8], /contributors\.out\.log/);
  assert.equal(args[9], "/F");

  assert.deepEqual(parseScheduleArgs(["--status"]), { action: "status" });
  assert.deepEqual(parseScheduleArgs(["--install"]), { action: "install" });
  assert.deepEqual(parseScheduleArgs(["--uninstall"]), { action: "uninstall" });
  assert.match(parseScheduleArgs(["--install", "--status"]).error, /只能写一个/);
  assert.match(parseScheduleArgs(["--bogus"]).error, /不认识参数/);
});

test("installSchedule, uninstallSchedule and scheduleStatus work on macOS and Windows mocks", (t) => {
  const base = mkdtempSync(path.join(tmpdir(), "fuyu-contrib-sched-"));
  t.after(() => rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const home = path.join(base, "home");
  const dir = path.join(base, "dispatch");
  const calls = [];
  const mockSpawn = (cmd, args) => {
    calls.push([cmd, args]);
    return { status: 0, stdout: "", stderr: "" };
  };

  const macInstall = installSchedule({
    root: "/work/Fuyu",
    dir,
    platform: "darwin",
    env: { PATH: "/usr/bin:/bin" },
    node: "/opt/node",
    home,
    uid: 501,
    spawn: mockSpawn,
  });
  assert.equal(macInstall.ok, true);
  assert.equal(macInstall.where, plistPath(home));
  assert.ok(existsSync(plistPath(home)));
  assert.match(readFileSync(plistPath(home), "utf8"), /<integer>30<\/integer>/);
  assert.deepEqual(calls.map(([cmd, args]) => `${cmd} ${args[0]}`), ["launchctl bootout", "launchctl bootstrap"]);

  const macStatus = scheduleStatus({ dir, platform: "darwin", home, uid: 501, spawn: mockSpawn });
  assert.equal(macStatus.installed, true);
  assert.equal(macStatus.loaded, true);

  const macUninstall = uninstallSchedule({ platform: "darwin", home, uid: 501, spawn: mockSpawn });
  assert.equal(macUninstall.ok, true);
  assert.equal(existsSync(plistPath(home)), false);

  const winCalls = [];
  const winSpawn = (cmd, args) => {
    winCalls.push([cmd, args]);
    return { status: 0, stdout: "", stderr: "" };
  };
  const winInstall = installSchedule({
    root: "C:\\Fuyu",
    dir,
    platform: "win32",
    node: "C:\\node\\node.exe",
    spawn: winSpawn,
  });
  assert.equal(winInstall.ok, true);
  assert.equal(winCalls[0][0], "schtasks");
  assert.equal(winCalls[0][1][2], WINDOWS_TASK);

  const cliLines = [];
  const code = runScheduleCli(["--status"], {
    env: { FUYU_DISPATCH_DIR: dir },
    platform: "darwin",
    home,
    uid: 501,
    exists: () => false,
    spawn: () => ({ status: 1, stdout: "", stderr: "" }),
    log: (line) => cliLines.push(line),
  });
  assert.equal(code, 0);
  assert.match(cliLines.join("\n"), /状态：未安装/);

  const kept = [{ id: "g-1", name: "群友甲", feedback: 4, firstDate: "2026-12-01", avatar: null }];
  const fallback = fetchGroupMembers(kept, {
    dryRun: true,
    spawn: () => ({ status: 1, stdout: "", stderr: "fuxi-fb offline" }),
    warn: () => {},
  });
  assert.deepEqual(fallback, { members: kept, refreshed: false });
});
