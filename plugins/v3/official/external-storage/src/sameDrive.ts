import { statSync } from "node:fs";
import { parseMacDiskInfo, type CommandRunner } from "./drives.ts";
import type { ExternalDrive } from "./types.ts";

const CHECK_TIMEOUT_MS = 10_000;

export type DriveCheck = (drive: ExternalDrive) => Promise<boolean>;

export function deviceOf(root: string): number | null {
  try {
    return statSync(root).dev;
  } catch {
    return null;
  }
}

export function systemDriveCheck(platform: string, run: CommandRunner): DriveCheck {
  if (platform !== "darwin") return async () => true;
  return async (drive) => {
    const res = await run("diskutil", ["info", "-plist", drive.root], CHECK_TIMEOUT_MS);
    return res.code === 0 && parseMacDiskInfo(drive.root, res.stdout)?.id === drive.id;
  };
}
