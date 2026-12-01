import { join } from "node:path";
import type { InstallFailure, InstallState } from "./model.ts";
import type { RunOutcome } from "./runLines.ts";

export type InstallTarget = "everything" | "es";

export const WINGET_IDS: Record<InstallTarget, string> = {
  everything: "voidtools.Everything",
  es: "voidtools.Everything.Cli",
};

export const PROBE_TIMEOUT_MS = 20_000;
export const INSTALL_TIMEOUT_MS = 10 * 60_000;

const DONE_CODES = new Set([0x8a150061, 0x8a15002b, 0x8a15010d]);

const FAILURES: ReadonlyArray<readonly [InstallFailure, readonly number[]]> = [
  ["cancelled", [0x8a15010c]],
  ["admin", [0x8a150019]],
  ["network", [0x8a150107]],
  ["download", [0x8a150008]],
  ["hash", [0x8a150011]],
  ["not-found", [0x8a150010, 0x8a150014, 0x8a150017]],
  ["source", [0x8a15000b, 0x8a15000f, 0x8a150015]],
  ["policy", [0x8a15010f]],
  ["busy", [0x8a150101, 0x8a150102, 0x8a150103, 0x8a150111]],
  ["reboot", [0x8a150109, 0x8a15010a, 0x8a15010b]],
  ["old-winget", [0x8a150002]],
  ["installer", [0x8a150006]],
];

const ERROR_CANCELLED = /\b1223\b/;

export type WingetVerdict = { ok: true } | { ok: false; failure: InstallFailure; code: number | null; detail: string };

export function wingetCandidates(env: Record<string, string | undefined>): string[] {
  const found = ["winget"];
  if (env.LOCALAPPDATA) found.push(join(env.LOCALAPPDATA, "Microsoft", "WindowsApps", "winget.exe"));
  return found;
}

export function wingetInstallArgs(target: InstallTarget): string[] {
  return [
    "install",
    "--id",
    WINGET_IDS[target],
    "--exact",
    "--source",
    "winget",
    "--silent",
    "--accept-package-agreements",
    "--accept-source-agreements",
    "--disable-interactivity",
  ];
}

export function lastMessage(outcome: Pick<RunOutcome, "lines" | "stderr">): string {
  const text = [...outcome.lines, outcome.stderr].join("\n");
  const lines = text
    .split(/[\r\n]+/)
    .map((line) => line.replace(/[█▒░■□▓]+/g, " ").replace(/\s+/g, " ").trim())
    .filter((line) => /[\p{L}\p{N}]{2,}/u.test(line) && !/^[\d.,\s%/KMGB]+$/i.test(line));
  return (lines.at(-1) ?? "").slice(0, 200);
}

export function classifyWinget(outcome: RunOutcome): WingetVerdict {
  const detail = lastMessage(outcome);
  if (outcome.timedOut) return { ok: false, failure: "timeout", code: null, detail };
  if (outcome.code === null) return { ok: false, failure: "unknown", code: null, detail };
  const code = outcome.code >>> 0;
  if (code === 0 || DONE_CODES.has(code)) return { ok: true };
  if (code === 0x8a150006 && ERROR_CANCELLED.test(detail)) return { ok: false, failure: "cancelled", code, detail };
  const match = FAILURES.find(([, codes]) => codes.includes(code));
  return { ok: false, failure: match ? match[0] : "unknown", code, detail };
}

export interface InstallDeps {
  targets: readonly InstallTarget[];
  winget: readonly string[];
  run: (command: string, args: string[], timeoutMs: number) => Promise<RunOutcome>;
  start: () => Promise<unknown>;
  emit: (state: InstallState) => void;
  now?: () => number;
}

export async function installTools(deps: InstallDeps): Promise<InstallState> {
  const now = deps.now ?? Date.now;
  const total = deps.targets.length;
  const emit = (patch: Partial<InstallState>): InstallState => {
    const state: InstallState = { phase: "idle", step: 0, total, failure: null, code: null, detail: "", ...patch, at: now() };
    deps.emit(state);
    return state;
  };

  emit({ phase: "checking" });
  let winget: string | null = null;
  for (const candidate of deps.winget) {
    const probe = await deps.run(candidate, ["--version"], PROBE_TIMEOUT_MS);
    if (!probe.missing) {
      winget = candidate;
      break;
    }
  }
  if (!winget) return emit({ phase: "no-winget" });

  for (const [index, target] of deps.targets.entries()) {
    emit({ phase: target, step: index + 1 });
    const verdict = classifyWinget(await deps.run(winget, wingetInstallArgs(target), INSTALL_TIMEOUT_MS));
    if (!verdict.ok) {
      return emit({ phase: "failed", step: index + 1, failure: verdict.failure, code: verdict.code, detail: verdict.detail });
    }
  }

  emit({ phase: "starting", step: total });
  await deps.start();
  return emit({ phase: "done", step: total });
}
