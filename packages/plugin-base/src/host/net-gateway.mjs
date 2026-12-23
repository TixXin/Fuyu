import { randomBytes, timingSafeEqual } from "node:crypto";
import { once } from "node:events";
import http from "node:http";
import { HOP_BY_HOP_HEADERS, normalizeHeaders, sendDirectHop, toBodyBuffer } from "./net-hop.mjs";
import {
  MAX_REDIRECTS,
  compileNetworkPolicy,
  evaluateNetworkTarget,
  networkGatewayError,
  resolveVerifiedAddresses,
  undeclaredNetworkError,
} from "./net-policy.mjs";
import { TRUSTED_ROOTS, shouldBypassProxy } from "./proxy.mjs";
import { trustedRoots } from "./trusted-roots.mjs";

const REDIRECT_STATUSES = new Set([301, 302, 303, 307, 308]);
const MAX_PROXY_BODY_BYTES = 32 * 1024 * 1024;

function sameToken(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== b.length) return false;
  return timingSafeEqual(Buffer.from(a), Buffer.from(b));
}

function extractLocation(response) {
  if (!response || typeof response !== "object") return null;
  if (typeof response.headers?.get === "function") return response.headers.get("location");
  if (response.headers && typeof response.headers === "object") {
    for (const [k, v] of Object.entries(response.headers)) {
      if (k.toLowerCase() === "location") return Array.isArray(v) ? v[0] : String(v);
    }
  }
  return null;
}

function resolveNextRawUrl(location, baseUrl) {
  const trimmed = String(location).trim();
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(trimmed)) return trimmed;
  if (trimmed.startsWith("//")) return `${baseUrl.protocol}${trimmed}`;
  return new URL(trimmed, baseUrl).toString();
}

export class ControlledNetGateway {
  constructor({
    rulesOf = () => null,
    blockedPorts = () => [],
    onBlocked = null,
    onAllowed = null,
    fetchImpl = null,
    useRealTransport = true,
    upstreamProxy = null,
    lookupImpl = undefined,
    resolveExternalToken = null,
    roots = trustedRoots,
  } = {}) {
    this.rulesOf = rulesOf;
    this.blockedPorts = blockedPorts;
    this.onBlocked = onBlocked;
    this.onAllowed = onAllowed;
    this.fetchImpl = fetchImpl;
    this.useRealTransport = useRealTransport;
    this.upstreamProxy = upstreamProxy;
    this.lookupImpl = lookupImpl;
    this.resolveExternalToken = resolveExternalToken;
    this.roots = roots;
    this.tokens = new Map();
    this.tokensByPlugin = new Map();
    this.server = null;
    this.port = 0;
  }

  issueToken(plugin) {
    if (typeof plugin !== "string" || !plugin) throw new TypeError("ControlledNetGateway.issueToken requires a plugin id");
    const prev = this.tokensByPlugin.get(plugin);
    if (prev) this.tokens.delete(prev);
    const token = randomBytes(32).toString("hex");
    this.tokensByPlugin.set(plugin, token);
    this.tokens.set(token, plugin);
    return token;
  }

  revokeToken(plugin) {
    const prev = this.tokensByPlugin.get(plugin);
    if (!prev) return false;
    this.tokensByPlugin.delete(plugin);
    this.tokens.delete(prev);
    return true;
  }

  pluginForToken(given) {
    if (typeof given !== "string" || !given) return null;
    for (const [candidate, plugin] of this.tokens) {
      if (sameToken(given, candidate)) return plugin;
    }
    if (this.resolveExternalToken) {
      const ext = this.resolveExternalToken(given);
      if (typeof ext === "string" && ext) return ext;
    }
    return null;
  }

  allBlockedPorts() {
    const base = typeof this.blockedPorts === "function" ? this.blockedPorts() : this.blockedPorts;
    return this.port > 0 ? [...base, this.port] : [...base];
  }

  throughUpstreamProxy(hostname) {
    const proxy = this.upstreamProxy?.getConfig?.();
    return Boolean(proxy) && !shouldBypassProxy(hostname, proxy.bypass);
  }

  async execute({ plugin, input, init, url, method: explicitMethod, headers: explicitHeaders, body: explicitBody, redirect: explicitRedirect, signal: explicitSignal }) {
    if (typeof plugin !== "string" || !plugin) {
      throw networkGatewayError("refusing network request with unknown plugin identity", "ERR_ACCESS_DENIED");
    }
    const rawRules = this.rulesOf(plugin);
    if (rawRules === null) {
      throw networkGatewayError(`refusing network request for unregistered plugin ${plugin}`, "ERR_ACCESS_DENIED");
    }
    const policy = compileNetworkPolicy(rawRules);
    const rawTarget = input !== undefined ? input : url;
    let currentRaw = typeof rawTarget === "string" || rawTarget instanceof URL ? String(rawTarget) : typeof rawTarget?.url === "string" ? rawTarget.url : "";
    if (!currentRaw) throw new TypeError("Invalid URL");

    const reqObj = typeof Request !== "undefined" && rawTarget instanceof Request ? rawTarget : null;
    let method = String(explicitMethod ?? init?.method ?? reqObj?.method ?? "GET").toUpperCase();
    const redirectMode = String(explicitRedirect ?? init?.redirect ?? reqObj?.redirect ?? "follow");
    const signal = explicitSignal ?? init?.signal ?? reqObj?.signal;
    const headers = normalizeHeaders(explicitHeaders ?? init?.headers ?? reqObj?.headers);
    let bodyBuf =
      explicitBody !== undefined
        ? await toBodyBuffer(explicitBody)
        : init?.body !== undefined
          ? await toBodyBuffer(init.body)
          : reqObj && method !== "GET" && method !== "HEAD"
            ? Buffer.from(await reqObj.arrayBuffer())
            : null;

    let previousWasExternal = false;
    for (let hop = 0; hop <= MAX_REDIRECTS; hop += 1) {
      const verdict = evaluateNetworkTarget(currentRaw, policy, {
        blockedLocalPorts: this.allBlockedPorts(),
        previousWasExternal,
      });
      if (!verdict.ok) {
        if (verdict.host) this.onBlocked?.(plugin, verdict.host, verdict.reason);
        throw undeclaredNetworkError(plugin, verdict.host || "unknown", verdict.reason, verdict.port ? { port: verdict.port } : {});
      }

      let verifiedAddresses = null;
      if (!verdict.isLocal && (this.useRealTransport || this.lookupImpl)) {
        try {
          verifiedAddresses = await resolveVerifiedAddresses(verdict.hostname, this.lookupImpl);
        } catch (error) {
          if (error?.reason === "dns-rebinding-denied") this.onBlocked?.(plugin, verdict.hostname, error.reason);
          throw error;
        }
      }

      this.onAllowed?.(plugin, verdict.hostname);

      let response;
      if (!this.useRealTransport && this.fetchImpl) {
        if (hop === 0 && input !== undefined) {
          response = init === undefined ? await this.fetchImpl(input) : await this.fetchImpl(input, { ...init, redirect: "manual" });
        } else {
          response = await this.fetchImpl(verdict.url.toString(), { method, headers, body: bodyBuf ?? undefined, signal, redirect: "manual" });
        }
      } else if (this.fetchImpl && this.throughUpstreamProxy(verdict.hostname)) {
        response = await this.fetchImpl(verdict.url.toString(), { method, headers, body: bodyBuf ?? undefined, signal, redirect: "manual", [TRUSTED_ROOTS]: this.roots });
      } else {
        response = await sendDirectHop(verdict, { method, headers, bodyBuf, signal, verifiedAddresses, roots: this.roots });
      }

      const status = Number(response?.status ?? 200);
      const location = extractLocation(response);
      if (!REDIRECT_STATUSES.has(status) || !location) {
        if (response && typeof response === "object" && hop > 0) {
          try {
            Object.defineProperty(response, "url", { value: verdict.url.toString(), configurable: true });
            Object.defineProperty(response, "redirected", { value: true, configurable: true });
          } catch {}
        }
        return response;
      }
      if (redirectMode === "manual") return response;
      if (redirectMode === "error") throw Object.assign(new TypeError("redirect mode is set to error"), { code: "redirect-error" });
      if (hop === MAX_REDIRECTS) throw Object.assign(new TypeError("maximum redirect count reached"), { code: "redirect-limit" });

      const nextRaw = resolveNextRawUrl(location, verdict.url);
      let nextParsed = null;
      try {
        nextParsed = new URL(nextRaw);
      } catch {}
      if (status === 303 || ((status === 301 || status === 302) && method === "POST")) {
        method = "GET";
        bodyBuf = null;
        delete headers["content-length"];
        delete headers["content-type"];
      }
      if (!nextParsed || nextParsed.origin !== verdict.url.origin) {
        delete headers.authorization;
        delete headers.cookie;
      }
      previousWasExternal = previousWasExternal || !verdict.isLocal;
      currentRaw = nextRaw;
    }
    throw Object.assign(new TypeError("maximum redirect count reached"), { code: "redirect-limit" });
  }

  async open({ host = "127.0.0.1", port = 0 } = {}) {
    if (this.server) return this.port;
    const server = http.createServer((req, res) => void this.handleProxyRequest(req, res));
    server.on("connect", (_req, socket) => {
      socket.write("HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nCONNECT tunnel denied by Fuyu controlled network gateway\r\n");
      socket.destroy();
    });
    server.listen(port, host);
    await once(server, "listening");
    this.server = server;
    this.port = server.address().port;
    return this.port;
  }

  async handleProxyRequest(req, res) {
    const auth = String(req.headers["proxy-authorization"] ?? "");
    const token = auth.startsWith("Bearer ") ? auth.slice(7).trim() : "";
    const plugin = this.pluginForToken(token);
    if (!plugin) {
      res.writeHead(407, { "content-type": "application/json", "x-fuyu-error-code": "ERR_ACCESS_DENIED" });
      res.end(JSON.stringify({ code: "ERR_ACCESS_DENIED", message: "missing or invalid proxy token" }));
      return;
    }
    const targetUrl = typeof req.headers["x-fuyu-target-url"] === "string" ? req.headers["x-fuyu-target-url"] : String(req.url ?? "");
    const redirect = typeof req.headers["x-fuyu-redirect"] === "string" ? req.headers["x-fuyu-redirect"] : "follow";
    const chunks = [];
    let total = 0;
    try {
      for await (const chunk of req) {
        total += chunk.length;
        if (total > MAX_PROXY_BODY_BYTES) {
          res.writeHead(413, { "content-type": "application/json", "x-fuyu-error-code": "payload-too-large" });
          res.end(JSON.stringify({ code: "payload-too-large", message: "request body exceeds gateway limit" }));
          return;
        }
        chunks.push(chunk);
      }
    } catch {
      res.destroy();
      return;
    }
    const body = chunks.length > 0 ? Buffer.concat(chunks) : null;
    try {
      const response = await this.execute({ plugin, url: targetUrl, method: req.method ?? "GET", headers: req.headers, body, redirect });
      const outHeaders = {};
      if (typeof response?.headers?.forEach === "function") {
        response.headers.forEach((value, key) => {
          const lower = key.toLowerCase();
          if (!HOP_BY_HOP_HEADERS.has(lower) && lower !== "content-encoding" && lower !== "content-length") outHeaders[lower] = value;
        });
      }
      if (response?.url) outHeaders["x-fuyu-final-url"] = String(response.url);
      if (response?.redirected) outHeaders["x-fuyu-redirected"] = "1";
      const buf = response && typeof response.arrayBuffer === "function" ? Buffer.from(await response.arrayBuffer()) : Buffer.alloc(0);
      outHeaders["content-length"] = String(buf.length);
      res.writeHead(response?.status ?? 200, response?.statusText ?? "", outHeaders);
      res.end(buf);
    } catch (error) {
      const code = String(error?.code ?? "network-gateway-error");
      const status = code === "undeclared-network" || code === "ERR_ACCESS_DENIED" ? 403 : 502;
      const errHeaders = { "content-type": "application/json", "x-fuyu-gateway-error": "1", "x-fuyu-error-code": code };
      if (error?.host) errHeaders["x-fuyu-error-host"] = String(error.host);
      if (error?.reason) errHeaders["x-fuyu-error-reason"] = String(error.reason);
      res.writeHead(status, errHeaders);
      res.end(JSON.stringify({ code, message: String(error?.message ?? error), host: error?.host ?? null, reason: error?.reason ?? null }));
    }
  }

  async serializeExecute(params) {
    const body = typeof params?.bodyBase64 === "string" && params.bodyBase64 ? Buffer.from(params.bodyBase64, "base64") : null;
    const response = await this.execute({
      plugin: params?.plugin,
      url: params?.url,
      method: params?.method ?? "GET",
      headers: params?.headers ?? {},
      body,
      redirect: params?.redirect ?? "follow",
    });
    const headers = [];
    if (typeof response?.headers?.forEach === "function") {
      response.headers.forEach((value, key) => {
        if (key.toLowerCase() !== "content-encoding") headers.push([key, value]);
      });
    }
    const buf = response && typeof response.arrayBuffer === "function" ? Buffer.from(await response.arrayBuffer()) : Buffer.alloc(0);
    return {
      status: response?.status ?? 200,
      statusText: response?.statusText ?? "",
      headers,
      bodyBase64: buf.length > 0 ? buf.toString("base64") : "",
      url: response?.url ?? String(params?.url ?? ""),
      redirected: Boolean(response?.redirected),
    };
  }

  async close() {
    const current = this.server;
    this.server = null;
    this.port = 0;
    this.tokens.clear();
    this.tokensByPlugin.clear();
    if (current) await new Promise((resolve) => current.close(() => resolve()));
  }
}
