import tls from "node:tls";
import { Worker } from "node:worker_threads";
import { outsidePlugins } from "./access.mjs";
import { networkGatewayError } from "./net-policy.mjs";

const UNKNOWN_ISSUER = new Set([
  "UNABLE_TO_GET_ISSUER_CERT",
  "UNABLE_TO_GET_ISSUER_CERT_LOCALLY",
  "UNABLE_TO_VERIFY_LEAF_SIGNATURE",
  "SELF_SIGNED_CERT_IN_CHAIN",
  "DEPTH_ZERO_SELF_SIGNED_CERT",
  "CERT_UNTRUSTED",
]);
const WAIT_MS = 15_000;
const READ_SYSTEM_ROOTS = 'require("node:worker_threads").parentPort.postMessage(require("node:tls").getCACertificates("system"));';

export function readSystemRoots() {
  return outsidePlugins(
    () =>
      new Promise((resolve, reject) => {
        const worker = new Worker(READ_SYSTEM_ROOTS, { eval: true, execArgv: [] });
        worker.unref();
        worker.once("message", resolve);
        worker.once("error", reject);
        worker.once("exit", () => reject(new Error("the system certificates were not read")));
      }),
  );
}

function withoutCertificateNames(error, hostname) {
  if (error?.code !== "ERR_TLS_CERT_ALTNAME_INVALID") return error;
  return networkGatewayError(`the certificate received for ${hostname} was issued to another name`, error.code);
}

export function createTrustedRoots({ read = readSystemRoots, waitMs = WAIT_MS } = {}) {
  let context = null;
  let reading = null;

  const load = async () => {
    try {
      const system = await read();
      if (Array.isArray(system) && system.length > 0) {
        context = tls.createSecureContext({ ca: [...tls.getCACertificates("default"), ...system] });
      }
    } catch {
      context = null;
    }
  };

  const loaded = (signal) => {
    reading ??= load();
    return new Promise((resolve) => {
      const finish = () => {
        clearTimeout(timer);
        signal?.removeEventListener("abort", finish);
        resolve(signal?.aborted ? null : context);
      };
      const timer = setTimeout(finish, waitMs);
      timer.unref?.();
      signal?.addEventListener("abort", finish, { once: true });
      if (signal?.aborted) finish();
      else void reading.then(finish);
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
          if (!UNKNOWN_ISSUER.has(error?.code)) throw error;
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
