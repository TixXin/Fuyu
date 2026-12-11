import { spawn } from "node:child_process";

export const RUN_TIMEOUT_MS = 60_000;
export const RUN_MAX_TIMEOUT_MS = 30 * 60_000;
export const OUTPUT_LIMIT = 16 * 1024 * 1024;
export const MAX_ARGS = 1024;
export const MAX_ARG_BYTES = 256 * 1024;
const BASE_ENV = ["PATH", "Path", "SystemRoot", "SYSTEMROOT", "WINDIR", "TEMP", "TMP", "TMPDIR", "HOME", "USERPROFILE", "LANG", "LC_ALL"];

function runError(code, message) {
  return Object.assign(new Error(message), { code });
}

export function baseEnv(source = process.env) {
  return Object.fromEntries(BASE_ENV.filter((key) => typeof source[key] === "string").map((key) => [key, source[key]]));
}

export function checkArgs(args) {
  if (args === undefined) return [];
  if (!Array.isArray(args) || args.length > MAX_ARGS || !args.every((arg) => typeof arg === "string" && !arg.includes("\0"))) {
    throw runError("bad-arguments", `ctx.process.run takes at most ${MAX_ARGS} arguments, each a string without NUL`);
  }
  if (args.reduce((total, arg) => total + Buffer.byteLength(arg), 0) > MAX_ARG_BYTES) throw runError("bad-arguments", `the arguments add up to more than ${MAX_ARG_BYTES} bytes`);
  return [...args];
}

export function checkOptions(options = {}) {
  if (options === null || typeof options !== "object" || Array.isArray(options)) throw runError("bad-arguments", "ctx.process.run options must be an object");
  const { cwd, env, timeoutMs = RUN_TIMEOUT_MS, stdin, signal, encoding = "utf8" } = options;
  if (cwd !== undefined && (typeof cwd !== "string" || cwd === "")) throw runError("bad-arguments", "cwd must be a folder path");
  if (env !== undefined && (env === null || typeof env !== "object" || !Object.values(env).every((value) => typeof value === "string"))) throw runError("bad-arguments", "env must map names to strings");
  if (!Number.isInteger(timeoutMs) || timeoutMs <= 0 || timeoutMs > RUN_MAX_TIMEOUT_MS) throw runError("bad-arguments", `timeoutMs must be 1 to ${RUN_MAX_TIMEOUT_MS}`);
  if (stdin !== undefined && typeof stdin !== "string" && !(stdin instanceof Uint8Array)) throw runError("bad-arguments", "stdin must be a string or bytes");
  if (encoding !== "utf8" && encoding !== "base64") throw runError("bad-arguments", 'encoding must be "utf8" or "base64"');
  return { cwd, env: env ?? {}, timeoutMs, stdin, signal, encoding };
}

function collector() {
  const chunks = [];
  let size = 0;
  let cut = false;
  return {
    add(chunk) {
      if (size >= OUTPUT_LIMIT) {
        cut = true;
        return;
      }
      const room = OUTPUT_LIMIT - size;
      const part = chunk.length > room ? chunk.subarray(0, room) : chunk;
      if (part.length < chunk.length) cut = true;
      chunks.push(part);
      size += part.length;
    },
    text: (encoding) => Buffer.concat(chunks, size).toString(encoding),
    get cut() {
      return cut;
    },
  };
}

function endTree(child, platform) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  if (platform === "win32") {
    const killer = spawn("taskkill", ["/pid", String(child.pid), "/t", "/f"], { windowsHide: true, stdio: "ignore" });
    killer.on("error", () => child.kill());
    return;
  }
  child.kill("SIGKILL");
}

export function runProgram(file, args, options, { platform = process.platform, env = process.env, now = Date.now } = {}) {
  const { cwd, timeoutMs, stdin, signal, encoding } = options;
  const started = now();
  return new Promise((resolve, reject) => {
    if (signal?.aborted) {
      resolve({ code: null, signal: null, stdout: "", stderr: "", timedOut: false, aborted: true, truncated: false, durationMs: 0 });
      return;
    }
    let child;
    try {
      child = spawn(file, args, { cwd, env: { ...baseEnv(env), ...options.env }, shell: false, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
    } catch (error) {
      reject(runError("spawn", error?.message ?? String(error)));
      return;
    }
    const out = collector();
    const err = collector();
    let timedOut = false;
    let aborted = false;
    const timer = setTimeout(() => {
      timedOut = true;
      endTree(child, platform);
    }, timeoutMs);
    timer.unref?.();
    const onAbort = () => {
      aborted = true;
      endTree(child, platform);
    };
    signal?.addEventListener?.("abort", onAbort);
    child.stdout.on("data", (chunk) => out.add(chunk));
    child.stderr.on("data", (chunk) => err.add(chunk));
    child.stdin.on("error", () => {});
    if (stdin !== undefined) child.stdin.end(typeof stdin === "string" ? stdin : Buffer.from(stdin));
    else child.stdin.end();
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(runError("spawn", error?.message ?? String(error)));
    });
    child.on("close", (code, exitSignal) => {
      clearTimeout(timer);
      signal?.removeEventListener?.("abort", onAbort);
      resolve({ code, signal: exitSignal, stdout: out.text(encoding), stderr: err.text(encoding), timedOut, aborted, truncated: out.cut || err.cut, durationMs: now() - started });
    });
  });
}
