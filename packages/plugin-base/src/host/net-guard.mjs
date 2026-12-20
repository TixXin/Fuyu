import { AsyncLocalStorage } from "node:async_hooks";
import dgram from "node:dgram";
import dns from "node:dns";
import http from "node:http";
import http2 from "node:http2";
import https from "node:https";
import { syncBuiltinESMExports } from "node:module";
import net from "node:net";
import tls from "node:tls";
import { currentPlugin } from "./access.mjs";
import {
  createHttpProxySender as createRawHttpProxySender,
  createProxiedClientRequest,
  normalizeFetchRequest,
  serializedToResponse,
} from "./net-client-req.mjs";
import { isVerifiedOfficialOption } from "./tiers.mjs";

const bypassNetStorage = new AsyncLocalStorage();

export function withUnrestrictedNet(fn) {
  return bypassNetStorage.run(true, fn);
}

export function isNetGuardBypassed() {
  return bypassNetStorage.getStore() === true;
}

export function createHttpProxySender(options) {
  return createRawHttpProxySender({ ...options, withBypass: withUnrestrictedNet });
}

function rawSocketDeniedError(apiName) {
  const err = new Error(`Access to ${apiName} has been restricted; declare domains in fuyu.network and use fetch or ctx.http.fetch`);
  err.code = "ERR_ACCESS_DENIED";
  return err;
}

export const netRestricted = (meta) => Boolean(meta && meta.source !== "builtin" && meta.declared && !meta.official);

export const officialPlugin = (ctx, id) => [...(ctx?.loader?.entries() ?? [])].some((item) => item.options.id === id && isVerifiedOfficialOption(item.options));

export function installNetGuard({
  strictAll = false,
  pinnedPlugin = null,
  shouldInterceptPlugin = () => true,
  sendSerialized,
}) {
  if (typeof sendSerialized !== "function") {
    throw new TypeError("installNetGuard requires a sendSerialized transport");
  }
  const origFetch = globalThis.fetch;
  const origWebSocket = globalThis.WebSocket;
  const origHttp = { request: http.request, get: http.get, createServer: http.createServer };
  const origHttp2 = { connect: http2.connect, createServer: http2.createServer, createSecureServer: http2.createSecureServer };
  const origHttps = { request: https.request, get: https.get, createServer: https.createServer };
  const origNet = { connect: net.connect, createConnection: net.createConnection, createServer: net.createServer, socketConnect: net.Socket.prototype.connect };
  const origTls = { connect: tls.connect, createServer: tls.createServer };
  const origDgram = { createSocket: dgram.createSocket };
  const origDns = {
    lookup: dns.lookup,
    resolve: dns.resolve,
    resolve4: dns.resolve4,
    resolve6: dns.resolve6,
    pLookup: dns.promises.lookup,
    pResolve: dns.promises.resolve,
    pResolve4: dns.promises.resolve4,
    pResolve6: dns.promises.resolve6,
  };

  const activeCaller = () => {
    if (isNetGuardBypassed()) return { intercept: false, plugin: null };
    if (pinnedPlugin) return { intercept: true, plugin: pinnedPlugin };
    const id = currentPlugin();
    if (strictAll) return { intercept: true, plugin: shouldInterceptPlugin(id) ? id : null };
    if (id && shouldInterceptPlugin(id)) return { intercept: true, plugin: id };
    return { intercept: false, plugin: null };
  };

  globalThis.fetch = async function guardedFetch(input, init) {
    const caller = activeCaller();
    if (!caller.intercept) return init === undefined ? origFetch(input) : origFetch(input, init);
    if (!caller.plugin) throw rawSocketDeniedError("fetch without verified plugin context");
    const normalized = await normalizeFetchRequest(input, init);
    const result = await sendSerialized({ plugin: caller.plugin, ...normalized });
    return serializedToResponse(result);
  };

  http.request = function guardedHttpRequest(a, b, c) {
    const caller = activeCaller();
    if (!caller.intercept) return origHttp.request.call(this, a, b, c);
    if (!caller.plugin) throw rawSocketDeniedError("http.request");
    return createProxiedClientRequest("http:", sendSerialized, caller.plugin, a, b, c);
  };
  http.get = function guardedHttpGet(a, b, c) {
    const caller = activeCaller();
    if (!caller.intercept) return origHttp.get.call(this, a, b, c);
    const req = http.request(a, b, c);
    req.end();
    return req;
  };
  https.request = function guardedHttpsRequest(a, b, c) {
    const caller = activeCaller();
    if (!caller.intercept) return origHttps.request.call(this, a, b, c);
    if (!caller.plugin) throw rawSocketDeniedError("https.request");
    return createProxiedClientRequest("https:", sendSerialized, caller.plugin, a, b, c);
  };
  https.get = function guardedHttpsGet(a, b, c) {
    const caller = activeCaller();
    if (!caller.intercept) return origHttps.get.call(this, a, b, c);
    const req = https.request(a, b, c);
    req.end();
    return req;
  };

  if (strictAll) {
    http.createServer = (...args) => {
      if (!isNetGuardBypassed()) throw rawSocketDeniedError("http.createServer");
      return origHttp.createServer(...args);
    };
    https.createServer = (...args) => {
      if (!isNetGuardBypassed()) throw rawSocketDeniedError("https.createServer");
      return origHttps.createServer(...args);
    };
  }

  const blockIfIntercepted = (name, orig) =>
    function guardedRawNet(...args) {
      if (activeCaller().intercept) throw rawSocketDeniedError(name);
      return orig.apply(this, args);
    };

  net.connect = blockIfIntercepted("net.connect", origNet.connect);
  net.createConnection = blockIfIntercepted("net.createConnection", origNet.createConnection);
  net.Socket.prototype.connect = blockIfIntercepted("net.Socket.connect", origNet.socketConnect);
  if (strictAll) net.createServer = blockIfIntercepted("net.createServer", origNet.createServer);

  tls.connect = blockIfIntercepted("tls.connect", origTls.connect);
  if (strictAll) tls.createServer = blockIfIntercepted("tls.createServer", origTls.createServer);
  http2.connect = blockIfIntercepted("http2.connect", origHttp2.connect);
  if (strictAll) {
    http2.createServer = blockIfIntercepted("http2.createServer", origHttp2.createServer);
    http2.createSecureServer = blockIfIntercepted("http2.createSecureServer", origHttp2.createSecureServer);
  }
  if (typeof origWebSocket === "function") {
    globalThis.WebSocket = new Proxy(origWebSocket, {
      construct(target, args, newTarget) {
        if (activeCaller().intercept) throw rawSocketDeniedError("WebSocket");
        return Reflect.construct(target, args, newTarget);
      },
    });
  }
  dgram.createSocket = blockIfIntercepted("dgram.createSocket", origDgram.createSocket);

  const bindsOnly = (hostname) => !strictAll && (hostname === "localhost" || net.isIP(hostname) !== 0);
  const guardedLookup = blockIfIntercepted("dns.lookup", origDns.lookup);
  dns.lookup = function lookup(hostname, ...rest) {
    return (bindsOnly(hostname) ? origDns.lookup : guardedLookup).call(this, hostname, ...rest);
  };
  dns.resolve = blockIfIntercepted("dns.resolve", origDns.resolve);
  dns.resolve4 = blockIfIntercepted("dns.resolve4", origDns.resolve4);
  dns.resolve6 = blockIfIntercepted("dns.resolve6", origDns.resolve6);
  for (const [prop, origKey] of [
    ["lookup", "pLookup"],
    ["resolve", "pResolve"],
    ["resolve4", "pResolve4"],
    ["resolve6", "pResolve6"],
  ]) {
    dns.promises[prop] = async (...args) => {
      if (activeCaller().intercept) throw rawSocketDeniedError(`dns.promises.${prop}`);
      return origDns[origKey](...args);
    };
  }

  syncBuiltinESMExports();

  return () => {
    globalThis.fetch = origFetch;
    if (typeof origWebSocket === "function") globalThis.WebSocket = origWebSocket;
    Object.assign(http, origHttp);
    Object.assign(http2, origHttp2);
    Object.assign(https, origHttps);
    net.connect = origNet.connect;
    net.createConnection = origNet.createConnection;
    net.createServer = origNet.createServer;
    net.Socket.prototype.connect = origNet.socketConnect;
    Object.assign(tls, origTls);
    dgram.createSocket = origDgram.createSocket;
    dns.lookup = origDns.lookup;
    dns.resolve = origDns.resolve;
    dns.resolve4 = origDns.resolve4;
    dns.resolve6 = origDns.resolve6;
    dns.promises.lookup = origDns.pLookup;
    dns.promises.resolve = origDns.pResolve;
    dns.promises.resolve4 = origDns.pResolve4;
    dns.promises.resolve6 = origDns.pResolve6;
    syncBuiltinESMExports();
  };
}
