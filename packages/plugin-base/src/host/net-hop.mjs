import http from "node:http";
import https from "node:https";
import { networkGatewayError } from "./net-policy.mjs";

export const NULL_BODY_STATUSES = new Set([101, 204, 205, 304]);
export const HOP_BY_HOP_HEADERS = new Set([
  "connection",
  "keep-alive",
  "proxy-authenticate",
  "proxy-authorization",
  "te",
  "trailer",
  "transfer-encoding",
  "upgrade",
  "x-fuyu-target-url",
  "x-fuyu-redirect",
]);

export async function toBodyBuffer(body) {
  if (body === undefined || body === null) return null;
  if (Buffer.isBuffer(body)) return body;
  if (typeof body === "string") return Buffer.from(body, "utf8");
  if (body instanceof Uint8Array) return Buffer.from(body.buffer, body.byteOffset, body.byteLength);
  if (body instanceof ArrayBuffer) return Buffer.from(body);
  if (body instanceof URLSearchParams) return Buffer.from(body.toString(), "utf8");
  if (typeof body.arrayBuffer === "function") return Buffer.from(await body.arrayBuffer());
  return Buffer.from(String(body), "utf8");
}

export function normalizeHeaders(raw) {
  const out = {};
  if (!raw) return out;
  const entries = typeof raw.entries === "function" ? [...raw.entries()] : Object.entries(raw);
  for (const [k, v] of entries) {
    if (v === undefined || v === null) continue;
    const key = String(k).toLowerCase();
    if (HOP_BY_HOP_HEADERS.has(key)) continue;
    out[key] = Array.isArray(v) ? v.join(", ") : String(v);
  }
  return out;
}

function withoutCertificateNames(error, hostname) {
  if (error?.code !== "ERR_TLS_CERT_ALTNAME_INVALID") return error;
  return networkGatewayError(`the certificate received for ${hostname} was issued to another name`, error.code);
}

export function sendDirectHop(target, { method, headers, bodyBuf, signal, verifiedAddresses, timeoutMs = 45_000 }) {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) {
      reject(signal.reason ?? new DOMException("The operation was aborted.", "AbortError"));
      return;
    }
    const isHttps = target.url.protocol === "https:";
    const transport = isHttps ? https : http;
    const pinned = !target.isLocal && Array.isArray(verifiedAddresses) && verifiedAddresses.length > 0 ? verifiedAddresses[0] : null;
    const reqHeaders = { ...headers, host: target.url.host };
    if (bodyBuf && !Object.hasOwn(reqHeaders, "content-length")) {
      reqHeaders["content-length"] = String(bodyBuf.length);
    }
    const options = {
      protocol: target.url.protocol,
      hostname: target.url.hostname.replace(/^\[|\]$/g, ""),
      port: target.port,
      method,
      path: `${target.url.pathname}${target.url.search}`,
      headers: reqHeaders,
      agent: false,
      ...(isHttps && !target.isLocal ? { servername: target.hostname, rejectUnauthorized: true } : {}),
      ...(pinned
        ? {
            lookup: (_hostname, lookupOpts, callback) => {
              if (lookupOpts && typeof lookupOpts === "object" && lookupOpts.all) {
                callback(null, [{ address: pinned.address, family: pinned.family }]);
              } else {
                callback(null, pinned.address, pinned.family);
              }
            },
          }
        : {}),
    };
    const req = transport.request(options, (res) => {
      const chunks = [];
      res.on("data", (chunk) => chunks.push(chunk));
      res.once("end", () => {
        cleanup();
        const resHeaders = new Headers();
        for (const [key, value] of Object.entries(res.headers)) {
          if (Array.isArray(value)) {
            for (const item of value) resHeaders.append(key, item);
          } else if (typeof value === "string") {
            resHeaders.set(key, value);
          }
        }
        const status = res.statusCode ?? 200;
        const payload = NULL_BODY_STATUSES.has(status) ? null : Buffer.concat(chunks);
        resolve(new Response(payload, { status, statusText: res.statusMessage ?? "", headers: resHeaders }));
      });
      res.once("error", (err) => {
        cleanup();
        reject(err);
      });
    });
    const timer = timeoutMs > 0 ? setTimeout(() => req.destroy(networkGatewayError(`upstream request timed out after ${timeoutMs}ms`, "timeout")), timeoutMs) : null;
    timer?.unref?.();
    const onAbort = () => req.destroy(signal.reason ?? new DOMException("The operation was aborted.", "AbortError"));
    const cleanup = () => {
      if (timer) clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
    };
    signal?.addEventListener("abort", onAbort, { once: true });
    req.once("error", (err) => {
      cleanup();
      reject(target.isLocal ? err : withoutCertificateNames(err, target.hostname));
    });
    if (bodyBuf && bodyBuf.length > 0) req.write(bodyBuf);
    req.end();
  });
}
