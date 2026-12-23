import assert from "node:assert/strict";
import http from "node:http";
import https from "node:https";
import net from "node:net";
import { test } from "node:test";
import { ControlledNetGateway } from "../src/host/net-gateway.mjs";
import { createProxyFetch } from "../src/host/proxy.mjs";
import { createTrustedRoots, readSystemRoots } from "../src/host/trusted-roots.mjs";
import { selfSigned } from "./self-signed.mjs";

const HOST = "api.example.com";
const URL_ = `https://${HOST}/v1`;
const CHECKED = "93.184.216.34";
const UNTRUSTED = { code: "DEPTH_ZERO_SELF_SIGNED_CERT" };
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

async function open(t, route, port, read, options = {}) {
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
    roots: createTrustedRoots({ read, ...options }),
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

test("system certificates that cannot be read leave the first answer, and are not asked for again", async (t) => {
  const { port } = await site(t);
  for (const read of [async () => { throw new Error("locked"); }, async () => null, async () => ["not a certificate"], () => { throw new Error("no worker"); }]) {
    let reads = 0;
    const { get } = await open(t, ROUTES["without a proxy"], port, () => { reads += 1; return read(); });
    await assert.rejects(get(), UNTRUSTED);
    await assert.rejects(get(), UNTRUSTED);
    assert.equal(reads, 1);
    t.mock.restoreAll();
  }
});

test("slow system certificates hold a request up for a limited time, and count once they are there", async (t) => {
  const { port, cert } = await site(t);
  let arrive;
  const { get } = await open(t, ROUTES["without a proxy"], port, () => new Promise((resolve) => { arrive = resolve; }), { waitMs: 50 });
  await assert.rejects(get(), UNTRUSTED);
  await assert.rejects(get({ signal: AbortSignal.timeout(10) }));
  arrive([cert]);
  assert.equal(await (await get()).text(), "page");
});

test("requests that work never read the system certificates", async (t) => {
  const roots = createTrustedRoots({ read: async () => assert.fail("not needed") });
  assert.equal(await roots.connect(HOST, undefined, async (checked) => checked.rejectUnauthorized), true);
  await assert.rejects(roots.connect(HOST, undefined, async () => { throw Object.assign(new Error("offline"), { code: "ECONNREFUSED" }); }), { code: "ECONNREFUSED" });
});

test("the app's own requests through a proxy are not changed", async (t) => {
  checksTurnedOff(t);
  const { port } = await site(t);
  const proxyFetch = createProxyFetch();
  proxyFetch.setConfig({ url: (await httpTunnel(t, port)).url });
  assert.equal(await (await proxyFetch.fetch(URL_)).text(), "page");
});

test("reading the system certificates gives PEM text and leaves the host responsive", async () => {
  let ticks = 0;
  const timer = setInterval(() => (ticks += 1), 5);
  const certificates = await readSystemRoots();
  clearInterval(timer);
  assert.ok(Array.isArray(certificates));
  for (const certificate of certificates) assert.match(certificate, /^-----BEGIN CERTIFICATE-----/);
  assert.ok(ticks > 0);
});
