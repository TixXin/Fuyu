// eslint-disable-next-line fuyu/review-sensitive -- runs read-only git status and diff with argument array (no shell) inside a known session working directory
import { spawn } from "node:child_process";
import { accessSync, constants, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, isAbsolute, join } from "node:path";
import {
  GIT_KILL_GRACE_MS,
  buildReadOnlyGitArgs,
  sanitizeGitEnv,
  type ReadOnlyGitSubcommand,
} from "./sessionGitRules.ts";
import { isInsideRoot } from "./sessionGitFs.ts";
import { afterMs } from "./sessionGitQueue.ts";

export interface GitCommandOutcome {
  ok: boolean;
  code: number | null;
  stdout: string;
  stderr: string;
  truncated: boolean;
  timedOut: boolean;
  missing: boolean;
}

export type GitRunner = (
  cwd: string,
  subcommand: ReadOnlyGitSubcommand,
  args: readonly string[],
  options: { maxBytes: number; timeoutMs: number; disabledFilters?: readonly string[] },
) => Promise<GitCommandOutcome>;

export interface GitSessionLookup {
  agents?: {
    sessions(): Promise<{
      sessions?: {
        provider?: string;
        sessionId?: string;
        cwd?: string | null;
        remoteHost?: string | null;
      }[];
    }>;
  };
}

const DECODER = new TextDecoder("utf-8", { fatal: false });

function currentEnv(): Record<string, string | undefined> {
  const env = (globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env;
  return env ?? {};
}

function isWindows(): boolean {
  const platform = (globalThis as { process?: { platform?: string } }).process?.platform;
  return platform === "win32";
}

export function resolveGitExecutable(pathValue: string | undefined, excludeDirs: readonly string[]): string | null {
  if (!pathValue) return null;
  const names = isWindows() ? ["git.exe", "git.com"] : ["git"];
  for (const rawEntry of pathValue.split(delimiter)) {
    const entry = rawEntry.trim().replace(/^"(.*)"$/, "$1");
    if (!entry || !isAbsolute(entry)) continue;
    for (const name of names) {
      const candidate = join(entry, name);
      try {
        if (!statSync(candidate).isFile()) continue;
        if (!isWindows()) accessSync(candidate, constants.X_OK);
      } catch {
        continue;
      }
      if (excludeDirs.some((dir) => isInsideRoot(dir, candidate, true))) continue;
      return candidate;
    }
  }
  return null;
}

function concatBytes(chunks: readonly Uint8Array[], total: number): Uint8Array {
  const out = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

export function runGitProcess(
  gitPath: string,
  args: readonly string[],
  env: Record<string, string>,
  options: { maxBytes: number; timeoutMs: number; killGraceMs?: number },
): Promise<GitCommandOutcome> {
  const graceMs = options.killGraceMs ?? GIT_KILL_GRACE_MS;
  return new Promise((resolveRun) => {
    const outChunks: Uint8Array[] = [];
    const errChunks: Uint8Array[] = [];
    let outSize = 0;
    let errSize = 0;
    let truncated = false;
    let timedOut = false;
    let settled = false;
    let stopTimeout: () => void = () => undefined;
    let stopGrace: () => void = () => undefined;

    const finish = (outcome: Partial<GitCommandOutcome>) => {
      if (settled) return;
      settled = true;
      stopTimeout();
      stopGrace();
      const code = outcome.code ?? null;
      resolveRun({
        ok: (code === 0 || truncated) && !timedOut,
        code,
        stdout: DECODER.decode(concatBytes(outChunks, outSize)),
        stderr: DECODER.decode(concatBytes(errChunks, errSize)),
        truncated,
        timedOut,
        missing: false,
        ...outcome,
      });
    };

    let child: ReturnType<typeof spawn>;
    try {
      child = spawn(gitPath, args, {
        // eslint-disable-next-line fuyu/review-sensitive -- neutral working directory so no repository file can shadow git; the repo is passed with -C
        cwd: tmpdir(),
        env,
        shell: false,
        windowsHide: true,
        stdio: ["ignore", "pipe", "pipe"],
      });
    } catch {
      finish({ missing: true, ok: false });
      return;
    }

    const stop = () => {
      child.kill("SIGTERM");
      stopGrace();
      stopGrace = afterMs(() => {
        child.kill("SIGKILL");
        child.stdout?.destroy();
        child.stderr?.destroy();
        finish({ code: null });
      }, child.exitCode !== null || child.signalCode !== null ? 0 : graceMs);
    };

    stopTimeout = afterMs(() => {
      timedOut = true;
      stop();
    }, options.timeoutMs);

    child.stdout?.on("data", (chunk: Uint8Array) => {
      if (truncated) return;
      const room = options.maxBytes - outSize;
      if (room <= 0) {
        truncated = true;
        stop();
        return;
      }
      if (chunk.byteLength > room) {
        outChunks.push(chunk.subarray(0, room));
        outSize += room;
        truncated = true;
        stop();
        return;
      }
      outChunks.push(chunk);
      outSize += chunk.byteLength;
    });

    child.stderr?.on("data", (chunk: Uint8Array) => {
      const room = 16_384 - errSize;
      if (room <= 0) return;
      const part = chunk.byteLength > room ? chunk.subarray(0, room) : chunk;
      errChunks.push(part);
      errSize += part.byteLength;
    });

    child.on("error", (error) => {
      finish({ missing: error.code === "ENOENT", ok: false });
    });

    child.on("close", (code, signal) => {
      if (signal && !truncated) timedOut = true;
      finish({ code });
    });
  });
}

export function defaultGitRunner(
  cwd: string,
  subcommand: ReadOnlyGitSubcommand,
  rest: readonly string[],
  options: { maxBytes: number; timeoutMs: number; disabledFilters?: readonly string[] },
): Promise<GitCommandOutcome> {
  const env = sanitizeGitEnv(currentEnv());
  const gitPath = resolveGitExecutable(env.PATH ?? env.Path, [cwd]);
  if (!gitPath) {
    return Promise.resolve({ ok: false, code: null, stdout: "", stderr: "", truncated: false, timedOut: false, missing: true });
  }
  const args = ["-C", cwd, ...buildReadOnlyGitArgs(subcommand, rest, { disabledFilters: options.disabledFilters })];
  return runGitProcess(gitPath, args, env, options);
}
