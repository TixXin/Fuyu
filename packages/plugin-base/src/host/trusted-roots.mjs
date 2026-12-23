import { execFile } from "node:child_process";
import tls from "node:tls";
import { fileURLToPath } from "node:url";
import { outsidePlugins } from "./access.mjs";
import { networkGatewayError } from "./net-policy.mjs";
import { PRINT_SYSTEM_ROOTS } from "./system-roots.mjs";

const UNKNOWN_ISSUER = new Set([
  "UNABLE_TO_GET_ISSUER_CERT",
  "UNABLE_TO_GET_ISSUER_CERT_LOCALLY",
  "UNABLE_TO_VERIFY_LEAF_SIGNATURE",
  "SELF_SIGNED_CERT_IN_CHAIN",
  "DEPTH_ZERO_SELF_SIGNED_CERT",
  "CERT_UNTRUSTED",
]);
const WAIT_MS = 15_000;
const READ_LIMIT_MS = 120_000;
const RETRY_MS = 30 * 60_000;
const MAX_OUTPUT = 32 * 1024 * 1024;
const SYSTEM_ROOTS = fileURLToPath(new URL("./system-roots.mjs", import.meta.url));

const notFromTheSite = new WeakSet();

export function beforeTheSite(error) {
  if (error && typeof error === "object") notFromTheSite.add(error);
  return error;
}

export function readSystemRoots({ file = SYSTEM_ROOTS, limitMs = READ_LIMIT_MS } = {}) {
  return outsidePlugins(
    () =>
      new Promise((resolve, reject) => {
        const options = { timeout: limitMs, killSignal: "SIGKILL", maxBuffer: MAX_OUTPUT, windowsHide: true };
        const child = execFile(process.execPath, [file, PRINT_SYSTEM_ROOTS], options, (error, output) => {
          process.off("exit", stop);
          if (error) return reject(error);
          try {
            resolve(JSON.parse(output));
          } catch (unreadable) {
            reject(unreadable);
          }
        });
        const stop = () => child.kill("SIGKILL");
        process.once("exit", stop);
        for (const handle of [child, child.stdin, child.stdout, child.stderr]) handle?.unref?.();
      }),
  );
}

function withoutCertificateNames(error, hostname) {
  if (error?.code !== "ERR_TLS_CERT_ALTNAME_INVALID") return error;
  return networkGatewayError(`the certificate received for ${hostname} was issued to another name`, error.code);
}

export function createTrustedRoots({ read = readSystemRoots, waitMs = WAIT_MS, retryMs = RETRY_MS, now = () => performance.now() } = {}) {
  let context = null;
  let reading = null;
  let startedAt = 0;
  let failedAt = -Infinity;

  const load = async () => {
    try {
      const system = await read();
      if (Array.isArray(system) && system.length > 0) {
        context = tls.createSecureContext({ ca: [...tls.getCACertificates("default"), ...system] });
      }
    } catch {}
    if (!context) failedAt = now();
  };

  const loaded = (signal) => {
    if (context) return context;
    if (!reading) {
      if (now() - failedAt < retryMs) return null;
      startedAt = now();
      reading = load().then(() => {
        reading = null;
      });
    }
    const left = startedAt + waitMs - now();
    if (left <= 0) return null;
    return new Promise((resolve, reject) => {
      const done = () => {
        clearTimeout(timer);
        signal?.removeEventListener("abort", cancel);
        resolve(context);
      };
      const cancel = () => {
        clearTimeout(timer);
        reject(signal.reason);
      };
      const timer = setTimeout(done, left);
      timer.unref?.();
      if (signal?.aborted) return cancel();
      signal?.addEventListener("abort", cancel, { once: true });
      void reading.then(done);
    });
  };

  return {
    async connect(hostname, signal, attempt) {
      const checked = (secureContext) => attempt({ rejectUnauthorized: true, ...(secureContext ? { secureContext } : {}) });
      try {
        if (context) return await checked(context);
        try {
          return await checked(null);
        } catch (error) {
          if (!UNKNOWN_ISSUER.has(error?.code) || notFromTheSite.has(error)) throw error;
          const secureContext = await loaded(signal);
          if (!secureContext) throw error;
          return await checked(secureContext);
        }
      } catch (error) {
        throw withoutCertificateNames(error, hostname);
      }
    },
  };
}

export const trustedRoots = createTrustedRoots();
