import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export interface BridgeVersions {
  desktopVersion?: string;
  bridgeVersion?: string;
}

function cleanVersion(value: unknown): string | undefined {
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  return trimmed ? trimmed.slice(0, 64) : undefined;
}

function defaultArgv(): readonly string[] {
  const argv = (globalThis as { process?: { argv?: unknown } }).process?.argv;
  return Array.isArray(argv) ? argv.map((item) => String(item ?? "")) : [];
}

function defaultManifestPath(): string {
  return join(dirname(dirname(fileURLToPath(import.meta.url))), "package.json");
}

export function parseDesktopVersion(argv: readonly string[] = defaultArgv()): string | undefined {
  if (!Array.isArray(argv)) return undefined;
  for (let i = 0; i < argv.length; i += 1) {
    const arg = String(argv[i] ?? "");
    if (arg === "--app-version") {
      const next = cleanVersion(argv[i + 1]);
      if (next) return next;
    } else if (arg.startsWith("--app-version=")) {
      const next = cleanVersion(arg.slice("--app-version=".length));
      if (next) return next;
    }
  }
  return undefined;
}

export function readBridgeVersion(manifestPath: string | URL = defaultManifestPath()): string | undefined {
  try {
    const parsed = JSON.parse(readFileSync(manifestPath, "utf8")) as { version?: unknown };
    return cleanVersion(parsed?.version);
  } catch {
    return undefined;
  }
}

export function bridgeVersions(argv: readonly string[] = defaultArgv(), manifestPath?: string | URL): BridgeVersions {
  const desktopVersion = parseDesktopVersion(argv);
  const bridgeVersion = readBridgeVersion(manifestPath);
  return {
    ...(desktopVersion ? { desktopVersion } : {}),
    ...(bridgeVersion ? { bridgeVersion } : {}),
  };
}
