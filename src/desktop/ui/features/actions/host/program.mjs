import { execFile as nodeExecFile } from "node:child_process";
import { stat } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { createOutputEncoding, readOutput } from "./outputText.mjs";
import { stepError } from "./transform.mjs";

export const MAX_OUTPUT_BYTES = 1024 * 1024;
export const DEFAULT_RUN_TIMEOUT_MS = 15_000;
const HIDDEN_ENV = /TOKEN|KEY|SECRET|PASSWORD/i;
const systemEncoding = createOutputEncoding();

export function cleanEnv(env) {
  return Object.fromEntries(Object.entries(env).filter(([name]) => !HIDDEN_ENV.test(name)));
}

export function expandHome(path) {
  if (path === "~") return homedir();
  return /^~[\\/]/.test(path) ? join(homedir(), path.slice(2)) : path;
}

const isFolder = (path) => stat(path).then((found) => found.isDirectory(), () => false);

const badFolder = async (error, folder) => Boolean(folder) && String(error?.syscall).startsWith("spawn") && !(await isFolder(folder));

export function runProgram({ program, args, cwd, stdin, timeoutMs = DEFAULT_RUN_TIMEOUT_MS, signal, execFile = nodeExecFile, env = process.env, outputEncoding = systemEncoding }) {
  const folder = cwd ? expandHome(cwd) : undefined;
  const noFolder = () => stepError("no-folder", `the working folder ${cwd} does not exist or cannot be opened`);
  return new Promise((resolve, reject) => {
    let child;
    try {
      child = execFile(
        expandHome(program),
        args,
        { cwd: folder, env: cleanEnv(env), timeout: timeoutMs, maxBuffer: MAX_OUTPUT_BYTES, signal, windowsHide: true, shell: false, encoding: "buffer" },
        async (error, stdout, stderr) => {
          if (!error) return resolve(await readOutput(stdout, outputEncoding));
          if (signal?.aborted) return reject(signal.reason?.isStep ? signal.reason : stepError("canceled", "canceled"));
          if (await badFolder(error, folder)) return reject(noFolder());
          if (error.code === "ENOENT") return reject(stepError("not-found", `${program} was not found`));
          if (error.code === "EINVAL" && /\.(?:bat|cmd)$/i.test(program)) return reject(stepError("bad-input", `${program} is a batch file, which runs only through a shell; actions never use one`));
          if (error.code === "ERR_CHILD_PROCESS_STDIO_MAXBUFFER") return reject(stepError("too-large", `the output is larger than ${MAX_OUTPUT_BYTES} bytes`));
          if (error.killed) return reject(stepError("timeout", `${program} did not finish within ${timeoutMs} ms`));
          const said = (await readOutput(stderr, outputEncoding)).trim().split(/\r?\n/).slice(-3).join(" ").slice(0, 300);
          reject(stepError("exit", `${program} exited with ${error.code ?? error.signal}${said ? `: ${said}` : ""}`));
        },
      );
    } catch (error) {
      void badFolder(error, folder).then((bad) => reject(bad ? noFolder() : stepError("bad-input", String(error?.message ?? error))));
      return;
    }
    child.stdin?.on("error", () => undefined);
    child.stdin?.end(typeof stdin === "string" ? stdin : undefined);
  });
}

export function openExternal(url, { execFile = nodeExecFile, platform = process.platform } = {}) {
  const [program, args] =
    platform === "win32" ? ["rundll32.exe", ["url.dll,FileProtocolHandler", url]] : platform === "darwin" ? ["/usr/bin/open", [url]] : ["xdg-open", [url]];
  return new Promise((resolve, reject) => {
    execFile(program, args, { windowsHide: true, shell: false, timeout: 10_000 }, (error) => (error ? reject(stepError("open-failed", `could not open the address: ${error.message}`)) : resolve()));
  });
}
