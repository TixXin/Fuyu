import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

export const TASK = "FuyuRustDaily";
export const LOCAL_TIMES = ["03:45", "04:45"];
const WINDOW = { from: "19:30", to: "20:00" };

const xml = (value) => String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

export function inWindow(clock) {
  return clock >= WINDOW.from && clock < WINDOW.to;
}

export function taskXml({ node, root }) {
  const script = path.win32.join(root, "scripts", "progress", "daily", "daily.mjs");
  const triggers = LOCAL_TIMES.map((time) => `    <CalendarTrigger>
      <StartBoundary>2026-12-24T${time}:00</StartBoundary>
      <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>
    </CalendarTrigger>`).join("\n");
  return `<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
${triggers}
  </Triggers>
  <Principals>
    <Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT10M</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>conhost.exe</Command>
      <Arguments>${xml(`--headless "${node}" "${script}" --scheduled`)}</Arguments>
      <WorkingDirectory>${xml(root)}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
`;
}

function schtasks(args) {
  const result = spawnSync("schtasks", args, { encoding: "utf8", windowsHide: true });
  if (result.error || result.status !== 0) throw new Error(`schtasks 失败：${result.error?.message ?? `${result.stderr || result.stdout}`.trim()}`);
}

export function install({ root, node = process.execPath }) {
  const work = mkdtempSync(path.join(tmpdir(), "fuyu-daily-task-"));
  try {
    const file = path.join(work, "task.xml");
    writeFileSync(file, `\ufeff${taskXml({ node, root })}`, "utf16le");
    schtasks(["/Create", "/TN", TASK, "/XML", file, "/F"]);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

export function uninstall() {
  schtasks(["/Delete", "/TN", TASK, "/F"]);
}
