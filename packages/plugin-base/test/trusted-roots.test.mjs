import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { X509Certificate } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import https from "node:https";
import net from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { promisify } from "node:util";
import { ControlledNetGateway } from "../src/host/net-gateway.mjs";
import { createProxyFetch } from "../src/host/proxy.mjs";
import { thumbprintsIn, withoutDistrusted } from "../src/host/system-roots.mjs";
import { createTrustedRoots, readSystemRoots } from "../src/host/trusted-roots.mjs";
import { eventually } from "./peer-harness.mjs";
import { selfSigned } from "./self-signed.mjs";

const HOST = "api.example.com";
const URL_ = `https://${HOST}/v1`;
const CHECKED = "93.184.216.34";
const UNTRUSTED = { code: "DEPTH_ZERO_SELF_SIGNED_CERT" };
const alive = setInterval(() => {}, 1000);
after(() => clearInterval(alive));
const listen = (server) => new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server.address().port)));

function checksTurnedOff(t) {
  const before = process.env.NODE_TLS_REJECT_UNAUTHORIZED;
  process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";
  t.after(() => {
    if (before === undefined) delete process.env.NODE_TLS_REJECT_UNAUTHORIZED;
    else process.env.NODE_TLS_REJECT_UNAUTHORIZED = before;
  });
}

async function site(t, name = HOST) {
  const identity = selfSigned(name);
  const bodies = [];
  const server = https.createServer(identity, (req, res) => {
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      bodies.push(body);
      res.end("page");
    });
  });
  server.on("tlsClientError", () => {});
  const port = await listen(server);
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  return { cert: identity.cert, port, bodies };
}

function pipeTo(client, port, greeting) {
  const upstream = net.connect(port, "127.0.0.1", () => {
    client.write(greeting);
    client.pipe(upstream).pipe(client);
  });
  for (const [one, other] of [[client, upstream], [upstream, client]]) {
    one.on("error", () => {});
    one.on("close", () => other.destroy());
  }
}

async function httpTunnel(t, port) {
  const asked = [];
  const proxy = http.createServer();
  proxy.on("connect", (req, client) => {
    asked.push(req.url);
    pipeTo(client, port, "HTTP/1.1 200 Connection Established\r\n\r\n");
  });
  const url = `http://127.0.0.1:${await listen(proxy)}`;
  t.after(() => proxy.close());
  return { url, asked };
}

async function socks(t, port) {
  const asked = [];
  const proxy = net.createServer((client) => {
    client.on("error", () => {});
    client.once("data", () => {
      client.write(Buffer.from([5, 0]));
      client.once("data", (request) => {
        const end = 5 + request[4];
        asked.push(`${request.subarray(5, end)}:${request.readUInt16BE(end)}`);
        pipeTo(client, port, Buffer.from([5, 0, 0, 1, 0, 0, 0, 0, 0, 0]));
      });
    });
  });
  const url = `socks5://127.0.0.1:${await listen(proxy)}`;
  t.after(() => proxy.close());
  return { url, asked };
}

const ROUTES = {
  "without a proxy": { proxy: null },
  "to a host on the no-proxy list": { proxy: httpTunnel, bypass: [HOST] },
  "through an HTTP proxy": { proxy: httpTunnel },
  "through a SOCKS proxy": { proxy: socks },
};

async function open(t, route, port, read) {
  const proxyFetch = createProxyFetch(async () => assert.fail("a plugin request must not use the plain fetch"));
  const proxy = route.proxy ? await route.proxy(t, port) : null;
  if (proxy) proxyFetch.setConfig({ url: proxy.url, bypass: route.bypass ?? [] });
  const pinned = [];
  const original = https.request;
  t.mock.method(https, "request", (requested, onResponse) => {
    if (requested.host || !requested.lookup) return original(requested, onResponse);
    requested.lookup(HOST, { all: true }, (_error, list) => pinned.push(...list.map((item) => item.address)));
    return original({ ...requested, port, lookup: (_name, _options, done) => done(null, [{ address: "127.0.0.1", family: 4 }]) }, onResponse);
  });
  const gateway = new ControlledNetGateway({
    rulesOf: () => [HOST],
    fetchImpl: proxyFetch.fetch,
    upstreamProxy: proxyFetch,
    lookupImpl: async () => [{ address: CHECKED, family: 4 }],
    roots: createTrustedRoots({ read }),
  });
  return { get: (init = {}) => gateway.execute({ plugin: "@ann/app", url: URL_, ...init }), pinned, asked: proxy?.asked ?? [] };
}

for (const [name, route] of Object.entries(ROUTES)) {
  const tunnelled = route.proxy && !route.bypass;

  test(`plugin requests ${name} refuse an unknown certificate even when the environment turns checks off`, async (t) => {
    checksTurnedOff(t);
    const { port, bodies } = await site(t);
    const { get, pinned, asked } = await open(t, route, port, async () => []);
    await assert.rejects(get(), UNTRUSTED);
    assert.deepEqual(bodies, []);
    if (tunnelled) assert.deepEqual(asked, [`${HOST}:443`]);
    else {
      assert.deepEqual(pinned, [CHECKED]);
      assert.deepEqual(asked, []);
    }
  });

  test(`plugin requests ${name} accept what the system trusts, reading it once and sending the body once`, async (t) => {
    const { port, cert, bodies } = await site(t);
    let reads = 0;
    const { get } = await open(t, route, port, async () => { reads += 1; return [cert]; });
    assert.equal(await (await get({ method: "POST", body: "hello" })).text(), "page");
    assert.equal(await (await get()).text(), "page");
    assert.deepEqual(bodies, ["hello", ""]);
    assert.equal(reads, 1);
  });

  test(`plugin requests ${name} refuse a trusted certificate that belongs to another name`, async (t) => {
    checksTurnedOff(t);
    const { port, cert, bodies } = await site(t, "intranet.corp.test");
    const { get } = await open(t, route, port, async () => [cert]);
    await assert.rejects(get(), (error) => {
      assert.equal(error.code, "ERR_TLS_CERT_ALTNAME_INVALID");
      assert.doesNotMatch(JSON.stringify([error.message, error.stack, { ...error }]), /corp\.test/);
      return true;
    });
    assert.deepEqual(bodies, []);
  });
}

const unknownIssuer = async (checked) => {
  if (checked.secureContext) return "trusted";
  throw Object.assign(new Error("unknown issuer"), UNTRUSTED);
};
const settled = (promise) => Promise.race([promise.then(() => "answered", () => "answered"), new Promise((resolve) => setImmediate(() => resolve("waiting")))]);

test("system certificates that cannot be read leave the first answer, and are read again after half an hour", async () => {
  const { cert } = selfSigned(HOST);
  for (const read of [async () => { throw new Error("busy"); }, async () => null, async () => [], () => { throw new Error("not started"); }]) {
    let reads = 0;
    let clock = 0;
    const roots = createTrustedRoots({ read: () => (++reads === 1 ? read() : [cert]), now: () => clock });
    await assert.rejects(roots.connect(HOST, undefined, unknownIssuer), UNTRUSTED);
    clock = 30 * 60_000 - 1;
    await assert.rejects(roots.connect(HOST, undefined, unknownIssuer), UNTRUSTED);
    assert.equal(reads, 1);
    clock += 1;
    assert.equal(await roots.connect(HOST, undefined, unknownIssuer), "trusted");
    assert.equal(reads, 2);
  }
});

test("slow system certificates are waited for once in all, not once per request, and count when they arrive", async () => {
  let clock = 0;
  let arrive;
  const roots = createTrustedRoots({ read: () => new Promise((resolve) => { arrive = resolve; }), waitMs: 30, now: () => clock });
  await assert.rejects(roots.connect(HOST, undefined, unknownIssuer), UNTRUSTED);
  clock = 30;
  const second = roots.connect(HOST, undefined, unknownIssuer);
  assert.equal(await settled(second), "answered");
  await assert.rejects(second, UNTRUSTED);
  arrive([selfSigned(HOST).cert]);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(await roots.connect(HOST, undefined, unknownIssuer), "trusted");
});

test("a request that fails after the system certificates arrived uses them instead of reading again", async () => {
  let reads = 0;
  const roots = createTrustedRoots({ read: async () => { reads += 1; if (reads > 1) throw new Error("busy"); return [selfSigned(HOST).cert]; } });
  let failLate;
  const late = roots.connect(HOST, undefined, (checked) => (checked.secureContext ? unknownIssuer(checked) : new Promise((_resolve, reject) => { failLate = reject; })));
  assert.equal(await roots.connect(HOST, undefined, unknownIssuer), "trusted");
  failLate(Object.assign(new Error("unknown issuer"), UNTRUSTED));
  assert.equal(await late, "trusted");
  assert.equal(await roots.connect(HOST, undefined, unknownIssuer), "trusted");
  assert.equal(reads, 1);
});

test("a request cancelled while waiting reports the cancellation, not the certificate", async () => {
  const roots = createTrustedRoots({ read: () => new Promise(() => {}) });
  const controller = new AbortController();
  const request = roots.connect(HOST, controller.signal, unknownIssuer);
  assert.equal(await settled(request), "waiting");
  controller.abort(new Error("changed my mind"));
  await assert.rejects(request, /changed my mind/);
});

test("the certificate of the proxy server itself does not make the system certificates be read", async (t) => {
  const { port } = await site(t);
  const proxy = https.createServer(selfSigned("proxy.example.com"));
  proxy.on("tlsClientError", () => {});
  const url = `https://127.0.0.1:${await listen(proxy)}`;
  t.after(() => proxy.close());
  let reads = 0;
  const { get } = await open(t, { proxy: async () => ({ url, asked: [] }) }, port, async () => { reads += 1; return []; });
  await assert.rejects(get(), UNTRUSTED);
  assert.equal(reads, 0);
});

test("a certificate that Windows lists as distrusted is left out", () => {
  const [kept, distrusted] = [selfSigned("kept.example.com").cert, selfSigned("distrusted.example.com").cert];
  const thumbprint = new X509Certificate(distrusted).fingerprint.replaceAll(":", "");
  const listing = `\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\SystemCertificates\\Disallowed\\Certificates\\${thumbprint.toLowerCase()}\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Other\\1234\r\n`;
  assert.deepEqual([...thumbprintsIn(listing)], [thumbprint]);
  assert.deepEqual(withoutDistrusted([kept, distrusted], thumbprintsIn(listing)), [kept]);
  assert.deepEqual(withoutDistrusted([kept, distrusted], thumbprintsIn("")), [kept, distrusted]);
});

function stuckReader(t) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-roots-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "stuck.mjs");
  const pidFile = join(dir, "pid");
  writeFileSync(file, `import { writeFileSync } from "node:fs";\nwriteFileSync(${JSON.stringify(pidFile)}, String(process.pid));\nfor (;;) {}\n`);
  const gone = async () => {
    const pid = Number(readFileSync(pidFile, "utf8"));
    return eventually(() => {
      try {
        process.kill(pid, 0);
        return false;
      } catch {
        return true;
      }
    }, "the stuck reader is gone");
  };
  return { file, pidFile, gone };
}

test("a reader that hangs is killed when its time is up", async (t) => {
  const { file, gone } = stuckReader(t);
  await assert.rejects(readSystemRoots({ file, limitMs: 2000 }), { killed: true });
  await gone();
});

test("a host that exits takes a hanging reader with it", async (t) => {
  const { file, pidFile, gone } = stuckReader(t);
  const module = new URL("../src/host/trusted-roots.mjs", import.meta.url).href;
  const script = `import { existsSync } from "node:fs";
import { readSystemRoots } from ${JSON.stringify(module)};
readSystemRoots({ file: ${JSON.stringify(file)} }).catch(() => {});
setInterval(() => existsSync(${JSON.stringify(pidFile)}) && process.exit(0), 20);`;
  await promisify(execFile)(process.execPath, ["--input-type=module", "-e", script]);
  await gone();
});

test("requests that work never read the system certificates", async () => {
  let reads = 0;
  const roots = createTrustedRoots({ read: async () => { reads += 1; return []; } });
  assert.equal(await roots.connect(HOST, undefined, async (checked) => checked.rejectUnauthorized), true);
  await assert.rejects(roots.connect(HOST, undefined, async () => { throw Object.assign(new Error("offline"), { code: "ECONNREFUSED" }); }), { code: "ECONNREFUSED" });
  assert.equal(reads, 0);
});

test("the app's own requests through a proxy are not changed", async (t) => {
  checksTurnedOff(t);
  const { port } = await site(t);
  const proxyFetch = createProxyFetch();
  proxyFetch.setConfig({ url: (await httpTunnel(t, port)).url });
  assert.equal(await (await proxyFetch.fetch(URL_)).text(), "page");
});

const readsAKeychain = process.platform === "darwin" && !process.env.GITHUB_ACTIONS ? "reads the keychains of this Mac, so on a Mac it only runs in node-compat.yml" : false;

test("reading the system certificates gives PEM text and leaves the host responsive", { skip: readsAKeychain }, async () => {
  let ticks = 0;
  const timer = setInterval(() => (ticks += 1), 5);
  const certificates = await readSystemRoots();
  clearInterval(timer);
  assert.ok(Array.isArray(certificates));
  for (const certificate of certificates) assert.match(certificate, /^-----BEGIN CERTIFICATE-----/);
  assert.ok(ticks > 0);
});
