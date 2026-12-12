import http from "node:http";
import https from "node:https";
import { Readable } from "node:stream";
import zlib from "node:zlib";
import { abortError } from "./proxy-tunnel.mjs";

const MAX_REDIRECTS = 20;
const NULL_BODY_STATUSES = new Set([101, 204, 205, 304]);
const REDIRECT_STATUSES = new Set([301, 302, 303, 307, 308]);
const ACCEPT_ENCODING = "gzip, deflate, br";
const IDLE_SOCKET_MS = 4000;

function decoderFor(encoding) {
  const value = String(encoding ?? "").trim().toLowerCase();
  if (value === "gzip" || value === "x-gzip") return zlib.createGunzip({ flush: zlib.constants.Z_SYNC_FLUSH, finishFlush: zlib.constants.Z_SYNC_FLUSH });
  if (value === "deflate") return zlib.createInflate({ flush: zlib.constants.Z_SYNC_FLUSH, finishFlush: zlib.constants.Z_SYNC_FLUSH });
  if (value === "br") return zlib.createBrotliDecompress({ flush: zlib.constants.BROTLI_OPERATION_FLUSH, finishFlush: zlib.constants.BROTLI_OPERATION_FLUSH });
  return null;
}

async function bodyBytes(body) {
  if (body == null) return null;
  if (typeof body === "string") return Buffer.from(body, "utf8");
  if (body instanceof ArrayBuffer) return Buffer.from(body);
  if (ArrayBuffer.isView(body)) return Buffer.from(body.buffer, body.byteOffset, body.byteLength);
  if (body instanceof URLSearchParams) return Buffer.from(body.toString(), "utf8");
  return Buffer.from(await new Response(body).arrayBuffer());
}

function contentTypeOf(body) {
  if (typeof body === "string") return "text/plain;charset=UTF-8";
  if (body instanceof URLSearchParams) return "application/x-www-form-urlencoded;charset=UTF-8";
  if (body instanceof Blob && body.type) return body.type;
  return null;
}

async function prepared(input, init) {
  const request = input instanceof Request ? input : null;
  const url = new URL(request ? request.url : String(input));
  const headers = new Headers(request?.headers);
  if (init.headers) for (const [key, value] of new Headers(init.headers).entries()) headers.set(key, value);
  const method = String(init.method ?? request?.method ?? "GET").toUpperCase();
  let body = null;
  if (init.body !== undefined && init.body !== null) {
    if (init.body instanceof FormData) {
      const encoded = new Request(url, { method: "POST", body: init.body });
      body = Buffer.from(await encoded.arrayBuffer());
      if (!headers.has("content-type")) headers.set("content-type", encoded.headers.get("content-type"));
    } else {
      body = await bodyBytes(init.body);
      const type = contentTypeOf(init.body);
      if (type && !headers.has("content-type")) headers.set("content-type", type);
    }
  } else if (request && request.body && method !== "GET" && method !== "HEAD") {
    body = Buffer.from(await request.arrayBuffer());
  }
  if ((method === "GET" || method === "HEAD") && body) throw new TypeError("Request with GET/HEAD method cannot have body.");
  return {
    url,
    method,
    headers,
    body,
    redirect: init.redirect ?? request?.redirect ?? "follow",
    signal: init.signal ?? request?.signal ?? null,
  };
}

function plainHeaders(headers, body) {
  const out = {};
  for (const [key, value] of headers.entries()) out[key] = value;
  if (!out["user-agent"]) out["user-agent"] = "Fuyu";
  if (!out.accept) out.accept = "*/*";
  if (!out["accept-encoding"]) out["accept-encoding"] = ACCEPT_ENCODING;
  if (body) out["content-length"] = String(body.length);
  else delete out["content-length"];
  return out;
}

function responseHeaders(raw) {
  const headers = new Headers();
  for (const [key, value] of Object.entries(raw)) {
    if (Array.isArray(value)) for (const entry of value) headers.append(key, entry);
    else if (typeof value === "string") headers.set(key, value);
  }
  return headers;
}

function toResponse(res, method, onDone) {
  const status = res.statusCode ?? 200;
  const headers = responseHeaders(res.headers);
  if (method === "HEAD" || NULL_BODY_STATUSES.has(status)) {
    res.resume();
    res.once("close", onDone);
    return new Response(null, { status, statusText: res.statusMessage ?? "", headers });
  }
  const decoder = decoderFor(res.headers["content-encoding"]);
  const source = decoder ? res.pipe(decoder) : res;
  if (decoder) res.once("error", (error) => decoder.destroy(error));
  source.once("close", onDone);
  return new Response(Readable.toWeb(source), { status, statusText: res.statusMessage ?? "", headers });
}

export function createDirectFetch(fallback = globalThis.fetch) {
  const agents = {
    "http:": new http.Agent({ keepAlive: true, timeout: IDLE_SOCKET_MS, maxFreeSockets: 4 }),
    "https:": new https.Agent({ keepAlive: true, timeout: IDLE_SOCKET_MS, maxFreeSockets: 4 }),
  };

  function sendOnce(url, method, headers, body, signal) {
    return new Promise((resolve, reject) => {
      if (signal?.aborted) return reject(abortError(signal));
      const transport = url.protocol === "https:" ? https : http;
      let answered = null;
      const onAbort = () => {
        const reason = abortError(signal);
        answered?.destroy(reason);
        req.destroy(reason);
      };
      const release = () => signal?.removeEventListener("abort", onAbort);
      const req = transport.request(url, { method, headers, agent: agents[url.protocol] }, (res) => {
        answered = res;
        resolve({ res, release });
      });
      req.once("error", (error) => {
        if (answered) return;
        release();
        reject(signal?.aborted ? abortError(signal) : new TypeError("fetch failed", { cause: error }));
      });
      signal?.addEventListener("abort", onAbort, { once: true });
      req.end(body ?? undefined);
    });
  }

  async function directFetch(input, init = {}) {
    let url;
    try {
      url = new URL(input instanceof Request ? input.url : String(input));
    } catch {
      return fallback(input, init);
    }
    if (url.protocol !== "http:" && url.protocol !== "https:") return fallback(input, init);
    const options = await prepared(input, init ?? {});
    let { method, body } = options;
    const headers = new Headers(options.headers);
    let current = options.url;
    for (let redirects = 0; ; redirects += 1) {
      const { res, release } = await sendOnce(current, method, plainHeaders(headers, body), body, options.signal);
      const location = res.headers.location;
      if (!REDIRECT_STATUSES.has(res.statusCode) || !location || options.redirect === "manual") {
        const response = toResponse(res, method, release);
        Object.defineProperty(response, "url", { value: current.toString() });
        if (redirects > 0) Object.defineProperty(response, "redirected", { value: true });
        return response;
      }
      release();
      res.resume();
      if (options.redirect === "error") throw new TypeError("fetch failed", { cause: new Error("unexpected redirect") });
      if (redirects >= MAX_REDIRECTS) throw new TypeError("fetch failed", { cause: new Error("redirect count exceeded") });
      const next = new URL(location, current);
      if (next.protocol !== "http:" && next.protocol !== "https:") throw new TypeError("fetch failed", { cause: new Error("URL scheme must be a HTTP(S) scheme") });
      if (res.statusCode === 303 ? method !== "HEAD" : (res.statusCode === 301 || res.statusCode === 302) && method === "POST") {
        method = "GET";
        body = null;
        for (const name of ["content-type", "content-length", "content-encoding", "content-language", "content-location"]) headers.delete(name);
      }
      if (next.origin !== current.origin) {
        headers.delete("authorization");
        headers.delete("cookie");
        headers.delete("proxy-authorization");
      }
      current = next;
    }
  }

  return directFetch;
}
