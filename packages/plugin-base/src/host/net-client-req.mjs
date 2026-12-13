import { EventEmitter } from "node:events";
import http from "node:http";
import { PassThrough } from "node:stream";
import { networkGatewayError, undeclaredNetworkError } from "./net-policy.mjs";

function reconstructGatewayError(payload, plugin) {
  const code = String(payload?.code ?? "network-gateway-error");
  if (code === "undeclared-network") {
    return undeclaredNetworkError(plugin, payload?.host ?? "unknown", payload?.reason ?? "undeclared-host");
  }
  return Object.assign(new Error(String(payload?.message ?? "network request blocked by gateway")), {
    code,
    ...(payload?.host ? { host: payload.host } : {}),
    ...(payload?.reason ? { reason: payload.reason } : {}),
  });
}

export function createHttpProxySender({ port, token, withBypass, rawHttpRequest = http.request }) {
  return ({ plugin, url, method = "GET", headers = {}, bodyBase64 = "", redirect = "follow" }) =>
    new Promise((resolve, reject) => {
      if (!Number.isInteger(port) || port <= 0 || typeof token !== "string" || !token) {
        reject(networkGatewayError("controlled network gateway is not configured", "network-gateway-unavailable"));
        return;
      }
      const bodyBuf = bodyBase64 ? Buffer.from(bodyBase64, "base64") : null;
      const reqHeaders = {};
      for (const [k, v] of Object.entries(headers ?? {})) {
        if (v !== undefined && v !== null) reqHeaders[String(k).toLowerCase()] = String(v);
      }
      reqHeaders["proxy-authorization"] = `Bearer ${token}`;
      reqHeaders["x-fuyu-target-url"] = String(url);
      reqHeaders["x-fuyu-redirect"] = String(redirect);
      if (bodyBuf) reqHeaders["content-length"] = String(bodyBuf.length);

      let req;
      try {
        const invoke = () =>
          rawHttpRequest(
            { hostname: "127.0.0.1", port, method, path: String(url), headers: reqHeaders, agent: false },
            (res) => {
              const chunks = [];
              res.on("data", (chunk) => chunks.push(chunk));
              res.once("end", () => {
                const buf = Buffer.concat(chunks);
                if (res.headers["x-fuyu-gateway-error"] === "1" || res.statusCode === 407) {
                  let parsed = null;
                  try {
                    parsed = JSON.parse(buf.toString("utf8"));
                  } catch {}
                  reject(
                    reconstructGatewayError(
                      parsed ?? {
                        code: res.headers["x-fuyu-error-code"] ?? "ERR_ACCESS_DENIED",
                        host: res.headers["x-fuyu-error-host"] ?? null,
                        reason: res.headers["x-fuyu-error-reason"] ?? null,
                        message: buf.toString("utf8") || "gateway denied network request",
                      },
                      plugin,
                    ),
                  );
                  return;
                }
                const outHeaders = [];
                for (const [k, v] of Object.entries(res.headers)) {
                  if (k.startsWith("x-fuyu-")) continue;
                  if (Array.isArray(v)) {
                    for (const item of v) outHeaders.push([k, item]);
                  } else if (typeof v === "string") {
                    outHeaders.push([k, v]);
                  }
                }
                resolve({
                  status: res.statusCode ?? 200,
                  statusText: res.statusMessage ?? "",
                  headers: outHeaders,
                  bodyBase64: buf.length > 0 ? buf.toString("base64") : "",
                  url: typeof res.headers["x-fuyu-final-url"] === "string" ? res.headers["x-fuyu-final-url"] : String(url),
                  redirected: res.headers["x-fuyu-redirected"] === "1",
                });
              });
              res.once("error", () => reject(networkGatewayError("controlled network gateway stream failed", "network-gateway-unavailable")));
            },
          );
        req = withBypass ? withBypass(invoke) : invoke();
      } catch {
        reject(networkGatewayError("controlled network gateway request failed to start", "network-gateway-unavailable"));
        return;
      }
      req.once("error", () => reject(networkGatewayError("controlled network gateway is unreachable", "network-gateway-unavailable")));
      if (bodyBuf && bodyBuf.length > 0) req.write(bodyBuf);
      req.end();
    });
}

export async function normalizeFetchRequest(input, init) {
  const rawUrl = typeof input === "string" || input instanceof URL ? String(input) : typeof input?.url === "string" ? input.url : "";
  if (!rawUrl) throw new TypeError("Invalid URL");
  const reqObj = typeof Request !== "undefined" && input instanceof Request ? input : null;
  const method = String(init?.method ?? reqObj?.method ?? "GET").toUpperCase();
  const redirect = String(init?.redirect ?? reqObj?.redirect ?? "follow");
  const mergedHeaders = new Headers(reqObj?.headers ?? undefined);
  if (init?.headers) {
    for (const [k, v] of new Headers(init.headers).entries()) mergedHeaders.set(k, v);
  }
  const headers = Object.fromEntries(mergedHeaders.entries());
  let bodyBuf = null;
  if (init?.body !== undefined && init?.body !== null) {
    if (Buffer.isBuffer(init.body)) bodyBuf = init.body;
    else if (typeof init.body === "string") bodyBuf = Buffer.from(init.body, "utf8");
    else if (init.body instanceof Uint8Array) bodyBuf = Buffer.from(init.body.buffer, init.body.byteOffset, init.body.byteLength);
    else if (init.body instanceof ArrayBuffer) bodyBuf = Buffer.from(init.body);
    else if (init.body instanceof URLSearchParams) bodyBuf = Buffer.from(init.body.toString(), "utf8");
    else bodyBuf = Buffer.from(String(init.body), "utf8");
  } else if (reqObj && method !== "GET" && method !== "HEAD") {
    bodyBuf = Buffer.from(await reqObj.arrayBuffer());
  }
  return {
    url: rawUrl,
    method,
    headers,
    bodyBase64: bodyBuf && bodyBuf.length > 0 ? bodyBuf.toString("base64") : "",
    redirect,
  };
}

export function serializedToResponse(serialized) {
  const nullBody = serialized.status === 101 || serialized.status === 204 || serialized.status === 205 || serialized.status === 304;
  const buf = !nullBody && serialized.bodyBase64 ? Buffer.from(serialized.bodyBase64, "base64") : null;
  const response = new Response(buf, {
    status: serialized.status ?? 200,
    statusText: serialized.statusText ?? "",
    headers: serialized.headers ?? [],
  });
  if (serialized.url) {
    try {
      Object.defineProperty(response, "url", { value: serialized.url, configurable: true });
      if (serialized.redirected) Object.defineProperty(response, "redirected", { value: true, configurable: true });
    } catch {}
  }
  return response;
}

function parseNodeHttpArgs(defaultProtocol, arg1, arg2, arg3) {
  let urlStr = "";
  let options = {};
  let callback = null;
  if (typeof arg1 === "string" || arg1 instanceof URL) {
    urlStr = String(arg1);
    if (typeof arg2 === "function") callback = arg2;
    else {
      options = arg2 && typeof arg2 === "object" ? arg2 : {};
      callback = typeof arg3 === "function" ? arg3 : null;
    }
  } else {
    options = arg1 && typeof arg1 === "object" ? arg1 : {};
    callback = typeof arg2 === "function" ? arg2 : null;
  }
  const protocol = options.protocol ?? (urlStr ? new URL(urlStr).protocol : defaultProtocol);
  if (!urlStr) {
    const host = options.hostname ?? options.host ?? "localhost";
    const portPart = options.port ? `:${options.port}` : "";
    const pathPart = options.path ?? "/";
    urlStr = `${protocol}//${host}${portPart}${pathPart.startsWith("/") ? pathPart : `/${pathPart}`}`;
  }
  return { url: urlStr, method: String(options.method ?? "GET").toUpperCase(), headers: options.headers ?? {}, callback };
}

export function createProxiedClientRequest(defaultProtocol, executeSerialized, plugin, arg1, arg2, arg3) {
  const emitter = new EventEmitter();
  const chunks = [];
  const headers = {};
  let parsed;
  try {
    parsed = parseNodeHttpArgs(defaultProtocol, arg1, arg2, arg3);
  } catch (err) {
    queueMicrotask(() => emitter.emit("error", err));
    return Object.assign(emitter, { write: () => false, end: () => emitter, destroy: () => emitter, setHeader: () => {}, getHeader: () => undefined, removeHeader: () => {}, setTimeout: () => emitter, abort: () => emitter });
  }
  for (const [k, v] of Object.entries(parsed.headers)) {
    if (v !== undefined) headers[k.toLowerCase()] = Array.isArray(v) ? v.join(", ") : String(v);
  }
  if (parsed.callback) emitter.once("response", parsed.callback);
  let ended = false;
  let aborted = false;

  const req = Object.assign(emitter, {
    setHeader(name, value) {
      headers[String(name).toLowerCase()] = Array.isArray(value) ? value.join(", ") : String(value);
    },
    getHeader: (name) => headers[String(name).toLowerCase()],
    removeHeader(name) {
      delete headers[String(name).toLowerCase()];
    },
    setTimeout(_ms, cb) {
      if (typeof cb === "function") emitter.once("timeout", cb);
      return req;
    },
    write(chunk, encoding, cb) {
      if (aborted || ended) return false;
      if (typeof encoding === "function") {
        cb = encoding;
        encoding = undefined;
      }
      if (chunk !== undefined && chunk !== null) {
        chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(String(chunk), encoding ?? "utf8"));
      }
      if (typeof cb === "function") queueMicrotask(cb);
      return true;
    },
    end(chunk, encoding, cb) {
      if (ended || aborted) return req;
      if (typeof chunk === "function") {
        cb = chunk;
        chunk = undefined;
      } else if (typeof encoding === "function") {
        cb = encoding;
        encoding = undefined;
      }
      if (chunk !== undefined && chunk !== null) req.write(chunk, encoding);
      ended = true;
      if (typeof cb === "function") emitter.once("finish", cb);
      queueMicrotask(async () => {
        emitter.emit("finish");
        if (aborted) return;
        try {
          const bodyBuf = chunks.length > 0 ? Buffer.concat(chunks) : null;
          const result = await executeSerialized({
            plugin,
            url: parsed.url,
            method: parsed.method,
            headers,
            bodyBase64: bodyBuf ? bodyBuf.toString("base64") : "",
            redirect: "manual",
          });
          if (aborted) return;
          const resStream = new PassThrough();
          resStream.statusCode = result.status ?? 200;
          resStream.statusMessage = result.statusText ?? "";
          resStream.headers = {};
          resStream.rawHeaders = [];
          for (const [k, v] of result.headers ?? []) {
            const lower = k.toLowerCase();
            resStream.rawHeaders.push(k, v);
            resStream.headers[lower] = resStream.headers[lower] ? `${resStream.headers[lower]}, ${v}` : v;
          }
          emitter.emit("response", resStream);
          if (result.bodyBase64) resStream.end(Buffer.from(result.bodyBase64, "base64"));
          else resStream.end();
        } catch (error) {
          if (!aborted) emitter.emit("error", error);
        }
      });
      return req;
    },
    destroy(error) {
      aborted = true;
      if (error) queueMicrotask(() => emitter.emit("error", error));
      return req;
    },
    abort() {
      aborted = true;
      return req;
    },
  });
  return req;
}
