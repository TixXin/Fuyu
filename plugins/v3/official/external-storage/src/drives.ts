// eslint-disable-next-line fuyu/review-sensitive -- queries mounted removable volumes and runs OS eject utilities
import { spawn, type ChildProcess } from "node:child_process";
import { readdirSync } from "node:fs";
import { join } from "node:path";
import type { ExternalDrive } from "./types.ts";

export interface CommandOutput {
  code: number | null;
  stdout: string;
  stderr: string;
}

export type CommandRunner = (command: string, args: readonly string[], timeoutMs: number) => Promise<CommandOutput>;

export type EjectResult = { ok: true } | { ok: false; busy: boolean; reason: string };

const LIST_TIMEOUT_MS = 30_000;
const EJECT_TIMEOUT_MS = 12000;

const WINDOWS_LIST_SCRIPT = [
  "[Console]::OutputEncoding=New-Object Text.UTF8Encoding $false",
  "$ErrorActionPreference='SilentlyContinue'",
  "$usbLetters=@{}",
  "Get-Disk | Where-Object { $_.BusType -eq 'USB' -or $_.IsRemovable } | ForEach-Object {",
  "  Get-Partition -DiskNumber $_.Number | Where-Object { $_.DriveLetter } | ForEach-Object {",
  "    $usbLetters[[string]$_.DriveLetter]=$true",
  "  }",
  "}",
  "$out=@()",
  "Get-CimInstance Win32_LogicalDisk | ForEach-Object {",
  "  $l=($_.DeviceID -replace ':','').Trim()",
  "  $dt=[int]$_.DriveType",
  "  if ($l -and ($dt -eq 2 -or ($dt -eq 3 -and $usbLetters.ContainsKey($l)))) {",
  "    $out += [PSCustomObject]@{",
  "      letter=$l",
  "      root=($l + ':\\')",
  "      label=[string]$_.VolumeName",
  "      driveType=$dt",
  "      busType=$(if($usbLetters.ContainsKey($l)){'USB'}else{'Removable'})",
  "      fileSystem=[string]$_.FileSystem",
  "      totalBytes=$_.Size",
  "      freeBytes=$_.FreeSpace",
  "      serial=[string]$_.VolumeSerialNumber",
  "    }",
  "  }",
  "}",
  "if ($out.Count -eq 0) { '[]' } else { $out | ConvertTo-Json -Compress }",
].join("\n");

export type ActiveChildren = Set<ChildProcess>;

export function stopChildren(children: ActiveChildren): void {
  for (const child of [...children]) {
    try {
      child.stdout?.destroy();
      child.stderr?.destroy();
      child.kill();
    } catch {
      continue;
    }
  }
  children.clear();
}

export function defaultCommandRunner(
  command: string,
  args: readonly string[],
  timeoutMs: number,
  schedule: (fn: () => void, ms: number) => () => void,
  activeChildren?: ActiveChildren,
): Promise<CommandOutput> {
  return new Promise((resolve) => {
    let stdout = "";
    let stderr = "";
    let settled = false;
    const child = spawn(command, args, { stdio: ["ignore", "pipe", "pipe"], windowsHide: true });
    child.unref();
    (child.stdout as unknown as { unref?: () => void } | null)?.unref?.();
    (child.stderr as unknown as { unref?: () => void } | null)?.unref?.();
    activeChildren?.add(child);
    const finish = (result: CommandOutput) => {
      if (settled) return;
      settled = true;
      activeChildren?.delete(child);
      cancelTimeout();
      resolve(result);
    };
    const cancelTimeout = schedule(() => {
      try {
        child.stdout?.destroy();
        child.stderr?.destroy();
        child.kill();
      } catch {
        void 0;
      }
      finish({ code: null, stdout, stderr: stderr || "timeout" });
    }, timeoutMs);
    child.stdout?.setEncoding("utf8");
    child.stderr?.setEncoding("utf8");
    child.stdout?.on("data", (chunk) => {
      stdout += chunk;
    });
    child.stderr?.on("data", (chunk) => {
      stderr += chunk;
    });
    child.on("error", (err) => finish({ code: -1, stdout, stderr: err.message }));
    child.on("close", (code) => finish({ code, stdout, stderr }));
  });
}

function finitePositive(value: unknown): number | null {
  const n = typeof value === "number" ? value : typeof value === "string" && value.trim() ? Number(value) : Number.NaN;
  return Number.isFinite(n) && n >= 0 ? n : null;
}

export function parseWindowsDrivesJson(stdout: string): ExternalDrive[] {
  const trimmed = stdout.trim();
  if (!trimmed) return [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(trimmed);
  } catch {
    return [];
  }
  const items = Array.isArray(parsed) ? parsed : parsed && typeof parsed === "object" ? [parsed] : [];
  const drives: ExternalDrive[] = [];
  const seen = new Set<string>();
  for (const item of items) {
    if (!item || typeof item !== "object") continue;
    const raw = item as Record<string, unknown>;
    const letter = typeof raw.letter === "string" ? raw.letter.trim().replace(/:$/, "").toUpperCase() : "";
    if (!/^[A-Z]$/.test(letter)) continue;
    const driveType = Number(raw.driveType ?? 0);
    if (driveType === 2 && !finitePositive(raw.totalBytes)) continue;
    const busType = typeof raw.busType === "string" ? raw.busType.trim().toUpperCase() : "";
    if (driveType !== 2 && !(driveType === 3 && busType === "USB")) continue;
    const root = `${letter}:\\`;
    const serial = typeof raw.serial === "string" ? raw.serial.trim() : "";
    const id = serial ? `win:${letter}:${serial}` : `win:${letter}`;
    if (seen.has(root)) continue;
    seen.add(root);
    const label = typeof raw.label === "string" ? raw.label.trim() : "";
    const fileSystem = typeof raw.fileSystem === "string" && raw.fileSystem.trim() ? raw.fileSystem.trim() : undefined;
    drives.push({
      id,
      root,
      name: label || `${letter}:`,
      letter,
      ...(fileSystem ? { fileSystem } : {}),
      totalBytes: finitePositive(raw.totalBytes),
      freeBytes: finitePositive(raw.freeBytes),
      removable: true,
    });
  }
  return drives.sort((a, b) => a.root.localeCompare(b.root));
}

const XML_ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };

function decodeXml(text: string): string {
  return text.replace(/&(?:#x([0-9a-f]+)|#(\d+)|(amp|lt|gt|quot|apos));/gi, (_all, hex?: string, dec?: string, name?: string) =>
    name ? XML_ENTITIES[name.toLowerCase()] : String.fromCodePoint(parseInt(hex ?? dec ?? "", hex ? 16 : 10)),
  );
}

function plistString(xml: string, key: string): string {
  const match = new RegExp(`<key>${key}</key>\\s*<string>([^<]*)</string>`).exec(xml);
  return match ? decodeXml(match[1]).trim() : "";
}

function plistInt(xml: string, key: string): number | null {
  const match = new RegExp(`<key>${key}</key>\\s*<integer>(-?\\d+)</integer>`).exec(xml);
  if (!match) return null;
  const n = Number(match[1]);
  return Number.isFinite(n) && n >= 0 ? n : null;
}

function plistBool(xml: string, key: string): boolean | null {
  const match = new RegExp(`<key>${key}</key>\\s*<(true|false)\\s*/>`).exec(xml);
  if (!match) return null;
  return match[1] === "true";
}

export function parseMacDiskInfo(mountPath: string, plistXml: string): ExternalDrive | null {
  if (!mountPath || !plistXml.includes("<plist")) return null;
  const internal = plistBool(plistXml, "Internal");
  const removable = plistBool(plistXml, "RemovableMediaOrExternalDevice") ?? plistBool(plistXml, "RemovableMedia") ?? false;
  const ejectable = plistBool(plistXml, "Ejectable") ?? false;
  const bus = plistString(plistXml, "BusProtocol").toUpperCase();
  const isExternal = internal === false || removable || ejectable || bus === "USB" || bus === "THUNDERBOLT";
  if (!isExternal || internal === true) return null;
  const mountPoint = plistString(plistXml, "MountPoint") || mountPath;
  if (mountPoint === "/") return null;
  const name = plistString(plistXml, "VolumeName") || mountPoint.split("/").filter(Boolean).at(-1) || mountPoint;
  const uuid = plistString(plistXml, "VolumeUUID") || plistString(plistXml, "DeviceIdentifier");
  const fileSystem = plistString(plistXml, "FilesystemName") || plistString(plistXml, "FilesystemType") || undefined;
  const totalBytes = plistInt(plistXml, "TotalSize") ?? plistInt(plistXml, "Size");
  const freeBytes =
    plistInt(plistXml, "APFSContainerFree") ?? plistInt(plistXml, "VolumeFreeSpace") ?? plistInt(plistXml, "FreeSpace");
  return {
    id: uuid ? `mac:${uuid}` : `mac:${mountPoint}`,
    root: mountPoint,
    name,
    ...(fileSystem ? { fileSystem } : {}),
    totalBytes,
    freeBytes,
    removable: true,
  };
}

function isJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

export async function listExternalDrives(platform: string, run: CommandRunner): Promise<ExternalDrive[] | null> {
  if (process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN === "1") return [];
  if (platform === "win32") {
    const res = await run("powershell.exe", ["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", WINDOWS_LIST_SCRIPT], LIST_TIMEOUT_MS);
    return res.code === 0 && isJson(res.stdout) ? parseWindowsDrivesJson(res.stdout) : null;
  }
  if (platform === "darwin") {
    let entries: string[] = [];
    try {
      entries = readdirSync("/Volumes");
    } catch {
      return null;
    }
    const drives: ExternalDrive[] = [];
    for (const entry of entries) {
      if (!entry || entry.startsWith(".")) continue;
      const mountPath = join("/Volumes", entry);
      const res = await run("diskutil", ["info", "-plist", mountPath], LIST_TIMEOUT_MS);
      if (res.code === null) return null;
      if (res.code !== 0) continue;
      const drive = parseMacDiskInfo(mountPath, res.stdout);
      if (drive) drives.push(drive);
    }
    return drives.sort((a, b) => a.name.localeCompare(b.name));
  }
  return [];
}

export async function ejectExternalDrive(
  drive: ExternalDrive,
  platform: string,
  run: CommandRunner,
): Promise<EjectResult> {
  if (process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN === "1") return { ok: true };
  if (platform === "win32") {
    const letter = drive.letter?.replace(/[^A-Z]/gi, "").toUpperCase();
    if (!letter) return { ok: false, busy: false, reason: "invalid-drive" };
    const script = [
      `$letter='${letter}:\\'`,
      "$shell=New-Object -ComObject Shell.Application",
      "$item=$shell.Namespace(17).ParseName($letter)",
      "if ($null -eq $item) { Write-Output 'GONE'; exit 0 }",
      "$item.InvokeVerb('Eject')",
      "Start-Sleep -Milliseconds 900",
      "if (Test-Path $letter) { Write-Output 'BUSY'; exit 2 } else { Write-Output 'OK'; exit 0 }",
    ].join("; ");
    const res = await run("powershell.exe", ["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script], EJECT_TIMEOUT_MS);
    if (res.code === 0) return { ok: true };
    const out = `${res.stdout} ${res.stderr}`.toUpperCase();
    return { ok: false, busy: res.code === 2 || out.includes("BUSY"), reason: res.stderr.trim() || "eject-failed" };
  }
  if (platform === "darwin") {
    const res = await run("diskutil", ["eject", drive.root], EJECT_TIMEOUT_MS);
    if (res.code === 0) return { ok: true };
    const text = `${res.stdout} ${res.stderr}`.toLowerCase();
    return {
      ok: false,
      busy: text.includes("in use") || text.includes("busy") || text.includes("failed to unmount"),
      reason: res.stderr.trim() || res.stdout.trim() || "eject-failed",
    };
  }
  return { ok: false, busy: false, reason: "unsupported" };
}
