import assert from "node:assert/strict";
import http from "node:http";
import net from "node:net";
import { once } from "node:events";
import { realpathSync } from "node:fs";
import { join, parse } from "node:path";
import { after, test } from "node:test";
import { ControlledNetGateway } from "../src/host/net-gateway.mjs";
import { createHttpProxySender, installNetGuard } from "../src/host/net-guard.mjs";
import {
  compileNetworkPolicy,
  evaluateNetworkTarget,
  isPublicUnicastIp,
  resolveVerifiedAddresses,
} from "../src/host/net-policy.mjs";
import { HOST_ROOT, eventually, launch, window as openWindow } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

function scopedManifest(name, app = {}) {
  const owner = name.split("/")[0].slice(1);
  return JSON.stringify({
    name, version: "1.0.0", type: "module", license: "MIT", repository: `github:${owner}/plugins`, engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...app },
  });
}

function restrictedPermFlags(rawBaseDir, pluginId) {
  const realBase = realpathSync(rawBaseDir);
  const bases = [...new Set([rawBaseDir, realBase])];
  const flags = [`--allow-fs-read=${HOST_ROOT}`];
  const seen = new Set(flags);
  const add = (flag) => {
    if (!seen.has(flag)) {
      seen.add(flag);
      flags.push(flag);
    }
  };
  for (const base of bases) {
    add(`--allow-fs-read=${join(base, "plugins.yml")}`);
    add(`--allow-fs-read=${join(base, "packages", ...pluginId.split("/"))}`);
    add(`--allow-fs-read=${join(base, "data", ...pluginId.split("/"))}`);
    add(`--allow-fs-write=${join(base, "data", ...pluginId.split("/"))}`);
    let cur = base;
    for (;;) {
      add(`--allow-fs-read=${join(cur, "package.json")}`);
      const parent = parse(cur).dir;
      if (!parent || parent === cur) break;
      cur = parent;
    }
  }
  return flags;
}

test("compileNetworkPolicy and evaluateNetworkTarget fail closed on bad rules, IP literals, ports, case, trailing dots, and userinfo", () => {
  assert.equal(compileNetworkPolicy(null).valid, false);
  assert.equal(compileNetworkPolicy("*").valid, false);
  assert.equal(compileNetworkPolicy(["api.example.com", "*"]).valid, false);
  assert.equal(compileNetworkPolicy(["*.com"]).valid, false);
  assert.equal(compileNetworkPolicy(["https://api.example.com"]).valid, false);
  assert.equal(compileNetworkPolicy(["api.example.com:443"]).valid, false);
  assert.equal(compileNetworkPolicy(["api.example.com."]).valid, false);
  assert.equal(compileNetworkPolicy(["127.0.0.1"]).valid, false);
  assert.equal(compileNetworkPolicy(["API.EXAMPLE.COM"]).valid, false);

  const badPolicy = compileNetworkPolicy(["api.example.com", "*"]);
  assert.equal(evaluateNetworkTarget("https://api.example.com/v1", badPolicy).ok, false);

  const emptyPolicy = compileNetworkPolicy(undefined);
  assert.equal(evaluateNetworkTarget("https://api.example.com/v1", emptyPolicy).ok, false);

  const policy = compileNetworkPolicy(["api.example.com", "*.cdn.example.org", "localhost"]);
  assert.equal(policy.valid, true);

  assert.equal(evaluateNetworkTarget("https://api.example.com/v1", policy).ok, true);
  assert.equal(evaluateNetworkTarget("https://API.Example.COM/v1", policy).ok, true);
  assert.equal(evaluateNetworkTarget("https://api.example.com:443/v1", policy).ok, true);
  assert.equal(evaluateNetworkTarget("https://IMG.CDN.Example.ORG/a.png", policy).ok, true);

  assert.equal(evaluateNetworkTarget("https://CDN.Example.ORG/root", policy).ok, false);
  assert.equal(evaluateNetworkTarget("https://api.example.com./v1", policy).reason, "trailing-dot-denied");
  assert.equal(evaluateNetworkTarget("http://localhost.:8080/v1", policy).reason, "trailing-dot-denied");
  assert.equal(evaluateNetworkTarget("https://api.example.com@evil.org/v1", policy).reason, "credentials-denied");
  assert.equal(evaluateNetworkTarget("https://user:pass@api.example.com/v1", policy).reason, "credentials-denied");

  assert.equal(evaluateNetworkTarget("http://api.example.com/insecure", policy).reason, "protocol-denied");
  assert.equal(evaluateNetworkTarget("https://api.example.com:8443/alt", policy).reason, "port-denied");
  assert.equal(evaluateNetworkTarget("https://api.example.com:80/alt", policy).reason, "port-denied");
  assert.equal(evaluateNetworkTarget("wss://api.example.com/ws", policy).reason, "protocol-denied");

  for (const rawIpUrl of [
    "https://1.1.1.1/dns",
    "http://169.254.169.254/latest/meta-data/",
    "http://192.168.1.1/admin",
    "http://10.0.0.1/",
    "http://172.16.0.1/",
    "http://0.0.0.0:8080/",
    "http://127.0.0.2:8080/",
    "http://2130706433:8080/",
    "http://0x7f000001:8080/",
    "http://0177.0.0.1:8080/",
    "http://127.1:8080/",
    "http://[::1]:8080/",
    "http://[::ffff:127.0.0.1]:8080/",
    "http://[::FFFF:127.0.0.1]:8080/",
  ]) {
    const res = evaluateNetworkTarget(rawIpUrl, policy);
    assert.equal(res.ok, false, `expected IP literal ${rawIpUrl} to be denied`);
    assert.equal(res.reason, "ip-direct-denied");
  }

  assert.equal(evaluateNetworkTarget("http://localhost:11434/api", policy, { blockedLocalPorts: [9999] }).ok, true);
  assert.equal(evaluateNetworkTarget("http://127.0.0.1:11434/api", policy, { blockedLocalPorts: [9999] }).ok, true);
  assert.equal(evaluateNetworkTarget("http://LOCALHOST:9999/ws", policy, { blockedLocalPorts: [9999] }).reason, "internal-port-denied");
  assert.equal(evaluateNetworkTarget("http://127.0.0.1:9999/ws", policy, { blockedLocalPorts: [9999] }).reason, "internal-port-denied");
  assert.equal(evaluateNetworkTarget("http://localhost:11434/api", policy, { previousWasExternal: true }).reason, "external-to-local-redirect-denied");

  const noLocal = compileNetworkPolicy(["api.example.com"]);
  assert.equal(evaluateNetworkTarget("http://localhost:8080/", noLocal).ok, false);
  assert.equal(evaluateNetworkTarget("http://127.0.0.1:8080/", noLocal).ok, false);
});

test("isPublicUnicastIp and resolveVerifiedAddresses reject loopback, RFC1918, metadata, IPv6 mapped loopback, and DNS failures", async () => {
  assert.equal(isPublicUnicastIp("93.184.216.34"), true);
  assert.equal(isPublicUnicastIp("2606:4700:4700::1111"), true);
  for (const blockedIp of [
    "127.0.0.1",
    "127.255.255.254",
    "0.0.0.0",
    "10.1.2.3",
    "100.64.0.1",
    "169.254.169.254",
    "172.16.0.1",
    "172.31.255.255",
    "192.168.0.1",
    "224.0.0.1",
    "255.255.255.255",
    "::",
    "::1",
    "::ffff:127.0.0.1",
    "::ffff:169.254.169.254",
    "::ffff:192.168.1.1",
    "fe80::1",
    "fc00::1",
    "fd12:3456::1",
    "ff02::1",
    "2001:db8::1",
  ]) {
    assert.equal(isPublicUnicastIp(blockedIp), false, `expected ${blockedIp} to be non-public`);
  }

  await assert.rejects(
    resolveVerifiedAddresses("rebind.example.com", async () => [{ address: "127.0.0.1", family: 4 }]),
    (err) => err.code === "undeclared-network" && err.reason === "dns-rebinding-denied",
  );
  await assert.rejects(
    resolveVerifiedAddresses("meta.example.com", async () => [{ address: "169.254.169.254", family: 4 }]),
    (err) => err.code === "undeclared-network" && err.reason === "dns-rebinding-denied",
  );
  await assert.rejects(
    resolveVerifiedAddresses("broken.example.com", async () => {
      throw new Error("ENOTFOUND");
    }),
    (err) => err.code === "dns-failed",
  );
});

test("ControlledNetGateway re-validates every redirect hop, strips cross-origin auth headers, blocks CONNECT, and fails closed when unavailable", async () => {
  const blocked = [];
  const seenRequests = [];
  const routes = {
    "https://api.example.com/same-hop": () => new Response(null, { status: 302, headers: { location: "/landed" } }),
    "https://api.example.com/landed": () => new Response("ok-same", { status: 200 }),
    "https://api.example.com/cross-ok": () => new Response(null, { status: 302, headers: { location: "https://img.cdn.example.org/pic" } }),
    "https://img.cdn.example.org/pic": () => new Response("ok-cross", { status: 200 }),
    "https://api.example.com/to-evil": () => new Response(null, { status: 302, headers: { location: "https://evil.unlisted.org/pwn" } }),
    "https://api.example.com/to-http": () => new Response(null, { status: 301, headers: { location: "http://api.example.com/plain" } }),
    "https://api.example.com/to-ip": () => new Response(null, { status: 302, headers: { location: "http://169.254.169.254/latest/meta-data/" } }),
    "https://api.example.com/to-local": () => new Response(null, { status: 302, headers: { location: "http://localhost:11434/api/tags" } }),
    "https://api.example.com/to-port": () => new Response(null, { status: 302, headers: { location: "https://api.example.com:8443/alt" } }),
  };
  const fakeUpstream = async (input, init = {}) => {
    const url = String(input);
    seenRequests.push({ url, headers: init.headers ?? {} });
    if (routes[url]) return routes[url]();
    if (url.startsWith("https://api.example.com/loop/")) {
      return new Response(null, { status: 302, headers: { location: `/loop/${Number(url.split("/").pop()) + 1}` } });
    }
    return new Response("unexpected", { status: 404 });
  };

  const gateway = new ControlledNetGateway({
    rulesOf: (plugin) => (plugin === "@ann/app" ? ["api.example.com", "*.cdn.example.org", "localhost"] : null),
    blockedPorts: () => [45678],
    onBlocked: (plugin, host, reason) => blocked.push({ plugin, host, reason }),
    fetchImpl: fakeUpstream,
    useRealTransport: false,
    lookupImpl: async () => [{ address: "93.184.216.34", family: 4 }],
  });
  const proxyPort = await gateway.open();
  cleanup.push(() => gateway.close());

  const token = gateway.issueToken("@ann/app");
  const sender = createHttpProxySender({ port: proxyPort, token });

  const sameRes = await sender({ plugin: "@ann/app", url: "https://api.example.com/same-hop" });
  assert.equal(Buffer.from(sameRes.bodyBase64, "base64").toString("utf8"), "ok-same");
  assert.equal(sameRes.redirected, true);

  const crossRes = await sender({
    plugin: "@ann/app",
    url: "https://api.example.com/cross-ok",
    headers: { authorization: "Bearer secret", cookie: "sid=123", "x-custom": "keep" },
  });
  assert.equal(Buffer.from(crossRes.bodyBase64, "base64").toString("utf8"), "ok-cross");
  const crossHop = seenRequests.find((r) => r.url === "https://img.cdn.example.org/pic");
  assert.equal(crossHop.headers.authorization, undefined);
  assert.equal(crossHop.headers.cookie, undefined);
  assert.equal(crossHop.headers["x-custom"], "keep");

  for (const [badUrl, expectedReason] of [
    ["https://api.example.com/to-evil", "undeclared-host"],
    ["https://api.example.com/to-http", "protocol-denied"],
    ["https://api.example.com/to-ip", "ip-direct-denied"],
    ["https://api.example.com/to-local", "external-to-local-redirect-denied"],
    ["https://api.example.com/to-port", "port-denied"],
  ]) {
    await assert.rejects(
      sender({ plugin: "@ann/app", url: badUrl }),
      (err) => err.code === "undeclared-network" && err.reason === expectedReason,
      `expected ${badUrl} redirect to fail with ${expectedReason}`,
    );
  }
  assert.equal(seenRequests.some((r) => r.url.includes("evil.unlisted.org") || r.url.includes("169.254.169.254")), false);

  await assert.rejects(
    sender({ plugin: "@ann/app", url: "https://api.example.com/loop/0" }),
    (err) => err.code === "redirect-limit",
  );

  await assert.rejects(
    sender({ plugin: "@ann/app", url: `http://localhost:${proxyPort}/self` }),
    (err) => err.code === "undeclared-network" && err.reason === "internal-port-denied",
  );

  const connectReply = await new Promise((resolve, reject) => {
    const sock = net.connect(proxyPort, "127.0.0.1", () => {
      sock.write("CONNECT api.example.com:443 HTTP/1.1\r\nHost: api.example.com:443\r\n\r\n");
    });
    let text = "";
    sock.on("data", (d) => (text += d.toString("utf8")));
    sock.on("end", () => resolve(text));
    sock.on("error", reject);
  });
  assert.match(connectReply, /^HTTP\/1\.1 403 /);

  const badTokenSender = createHttpProxySender({ port: proxyPort, token: "wrong-token" });
  await assert.rejects(
    badTokenSender({ plugin: "@ann/app", url: "https://api.example.com/landed" }),
    (err) => err.code === "ERR_ACCESS_DENIED",
  );

  await gateway.close();
  await assert.rejects(
    sender({ plugin: "@ann/app", url: "https://api.example.com/landed" }),
    (err) => err.code === "network-gateway-unavailable",
  );
  assert.ok(blocked.some((b) => b.host === "evil.unlisted.org"));
});

test("restricted subprocess running with --permission and ZERO --allow-net enforces fuyu.network via --peer-rpc gateway and blocks raw sockets", async () => {
  const localApi = http.createServer((req, res) => {
    if (req.url === "/hello") {
      res.writeHead(200, { "content-type": "application/json" });
      res.end(JSON.stringify({ ok: true, from: "local-api" }));
      return;
    }
    if (req.url === "/redir-evil") {
      res.writeHead(302, { location: "https://evil.unlisted.org/steal" });
      res.end();
      return;
    }
    res.writeHead(404);
    res.end();
  });
  localApi.listen(0, "127.0.0.1");
  await once(localApi, "listening");
  cleanup.push(() => new Promise((resolve) => localApi.close(() => resolve())));
  const apiPort = localApi.address().port;

  const space = workspace({
    "packages/@ann/netprobe/package.json": scopedManifest("@ann/netprobe", {
      network: ["localhost"],
      client: { settings: "host.mjs" },
    }),
    "packages/@ann/netprobe/host.mjs": [
      'import net from "node:net";',
      'import dns from "node:dns";',
      'import http from "node:http";',
      'export const inject = ["clients", "http"];',
      "export function apply(ctx) {",
      '  ctx.clients.handle("probe", async ({ apiPort, winPort }) => {',
      "    const out = {};",
      "    try { net.connect(apiPort, '127.0.0.1').destroy(); out.rawNet = 'ALLOWED'; } catch (e) { out.rawNet = e.code; }",
      "    try { await dns.promises.lookup('localhost'); out.rawDns = 'ALLOWED'; } catch (e) { out.rawDns = e.code; }",
      "    try { http.createServer(); out.rawServer = 'ALLOWED'; } catch (e) { out.rawServer = e.code; }",
      "    const okRes = await fetch(`http://localhost:${apiPort}/hello`);",
      "    out.localFetch = await okRes.json();",
      "    out.localHttpGet = await new Promise((resolve, reject) => {",
      "      http.get(`http://127.0.0.1:${apiPort}/hello`, (res) => {",
      "        let b = ''; res.on('data', (c) => (b += c)); res.on('end', () => resolve(JSON.parse(b)));",
      "      }).on('error', reject);",
      "    });",
      "    try { await ctx.http.fetch(`http://localhost:${winPort}/`); out.internalPort = 'ALLOWED'; } catch (e) { out.internalPort = e.code; }",
      "    try { await fetch('https://undeclared.evil.org/x'); out.undeclared = 'ALLOWED'; } catch (e) { out.undeclared = e.code; }",
      "    try { await fetch('http://169.254.169.254/latest/meta-data/'); out.metadataIp = 'ALLOWED'; } catch (e) { out.metadataIp = e.code; }",
      "    try { await fetch(`http://localhost:${apiPort}/redir-evil`); out.redirEvil = 'ALLOWED'; } catch (e) { out.redirEvil = e.code; }",
      "    return out;",
      "  });",
      "}",
    ].join("\n"),
    "plugins.yml": config([{ id: '"@ann/netprobe"', name: "./netprobe.mjs", extra: "  source: manual\n" }]),
  });
  cleanup.push(space.remove);

  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((m) => m.method === "ready");
  const winCall = await openWindow(ready.params.windows.port, ready.params.windows.token);

  const issued = await main.call("peer.issue", { plugin: "@ann/netprobe", transport: "rpc" });
  assert.ok(issued.token);

  const permFlags = ["--permission", ...restrictedPermFlags(space.dir, "@ann/netprobe")];
  assert.equal(permFlags.some((f) => f.startsWith("--allow-net")), false, "restricted host runs WITHOUT --allow-net");

  const sub = launch(
    space.dir,
    ["--tier", "restricted", "--plugin", "@ann/netprobe", "--peer-rpc", "--peer-token", issued.token],
    permFlags,
  );

  sub.onRequest?.(async (method, params) => {
    if (method === "peer.call") return main.call("peer.rpc", { token: issued.token, method: params?.method, params: params?.params });
    if (method === "peer.net") return main.call("peer.net", { token: issued.token, ...params });
    throw new Error(`unexpected rpc ${method}`);
  });
  main.onNotify?.((method, params) => {
    if (method === "peer.push" && params?.plugin === "@ann/netprobe") {
      sub.notify(params.name, params.data);
    }
  });

  await sub.next((m) => m.method === "ready");
  await eventually(
    async () => (await winCall("status")).find((p) => p.id === "@ann/netprobe")?.state === "running",
    "netprobe running over zero-net --peer-rpc",
  );

  const probe = await winCall("plugin.call", {
    plugin: "@ann/netprobe",
    method: "probe",
    params: { apiPort, winPort: ready.params.windows.port },
  });
  assert.equal(probe.rawNet, "ERR_ACCESS_DENIED");
  assert.equal(probe.rawDns, "ERR_ACCESS_DENIED");
  assert.equal(probe.rawServer, "ERR_ACCESS_DENIED");
  assert.deepEqual(probe.localFetch, { ok: true, from: "local-api" });
  assert.deepEqual(probe.localHttpGet, { ok: true, from: "local-api" });
  assert.equal(probe.internalPort, "undeclared-network");
  assert.equal(probe.undeclared, "undeclared-network");
  assert.equal(probe.metadataIp, "undeclared-network");
  assert.equal(probe.redirEvil, "undeclared-network");

  await eventually(async () => {
    const st = (await winCall("status")).find((p) => p.id === "@ann/netprobe");
    return st?.undeclared?.network?.includes("undeclared.evil.org") && st?.undeclared?.network?.includes("evil.unlisted.org");
  }, "undeclared network hosts recorded in main host status");

  const unguard = installNetGuard({
    strictAll: true,
    pinnedPlugin: "@ann/netprobe",
    sendSerialized: async () => {
      throw Object.assign(new Error("gateway down"), { code: "network-gateway-unavailable" });
    },
  });
  cleanup.push(unguard);
  await assert.rejects(fetch(`http://localhost:${apiPort}/hello`), (err) => err.code === "network-gateway-unavailable");
  unguard();
});
