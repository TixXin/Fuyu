import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import https from "node:https";
import { test } from "node:test";
import { ControlledNetGateway } from "../src/host/net-gateway.mjs";
import { isPublicUnicastIp, resolveVerifiedAddresses } from "../src/host/net-policy.mjs";

const v4 = (address) => ({ address, family: 4 });
const v6 = (address) => ({ address, family: 6 });
const denied = (reason) => (error) => error.code === "undeclared-network" && error.reason === reason;

function gatewayWith(answers, routes = {}) {
  const looked = [];
  const fetched = [];
  const gateway = new ControlledNetGateway({
    rulesOf: () => ["api.example.com", "*.cdn.example.org", "localhost"],
    useRealTransport: false,
    lookupImpl: async (host) => {
      looked.push(host);
      return answers[host] ?? [];
    },
    fetchImpl: async (url) => {
      fetched.push(String(url));
      const location = routes[String(url)];
      return location ? new Response(null, { status: 302, headers: { location } }) : new Response("ok", { status: 200 });
    },
  });
  return { looked, fetched, get: (url) => gateway.execute({ plugin: "@ann/app", url }) };
}

test("declared domains answered from the proxy fake-IP range are reachable", async () => {
  const { get } = gatewayWith({
    "api.example.com": [v4("198.18.0.244")],
    "img.cdn.example.org": [v4("198.19.255.254")],
  });
  assert.equal(await (await get("https://api.example.com/v1")).text(), "ok");
  assert.equal(await (await get("https://img.cdn.example.org/a.png")).text(), "ok");
});

test("a fake IP answer opens nothing else: undeclared hosts, addresses, plain http and other ports stay refused", async () => {
  const { get, looked, fetched } = gatewayWith({ "evil.example.net": [v4("198.18.0.9")], "api.example.com": [v4("198.18.0.244")] });
  await assert.rejects(get("https://evil.example.net/"), denied("undeclared-host"));
  await assert.rejects(get("https://198.18.0.244/"), denied("ip-direct-denied"));
  await assert.rejects(get("https://[::ffff:198.18.0.244]/"), denied("ip-direct-denied"));
  await assert.rejects(get("http://api.example.com/"), denied("protocol-denied"));
  await assert.rejects(get("https://api.example.com:8443/"), denied("port-denied"));
  assert.deepEqual(looked, []);
  assert.deepEqual(fetched, []);
  assert.equal(isPublicUnicastIp("198.18.0.244"), false);
});

test("a private, local or metadata address is still refused, alone or next to a fake IP", async () => {
  for (const address of ["10.0.0.8", "172.16.0.1", "192.168.1.1", "127.0.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0"]) {
    for (const answer of [[v4(address)], [v4("198.18.0.244"), v4(address)], [v4(address), v4("198.18.0.244")]]) {
      const { get, fetched } = gatewayWith({ "api.example.com": answer });
      await assert.rejects(get("https://api.example.com/"), denied("dns-rebinding-denied"), JSON.stringify(answer));
      assert.deepEqual(fetched, []);
    }
  }
  for (const address of ["::1", "fe80::1", "::ffff:192.168.1.1", "::ffff:198.18.0.244"]) {
    await assert.rejects(resolveVerifiedAddresses("api.example.com", async () => [v4("198.18.0.244"), v6(address)]), denied("dns-rebinding-denied"), address);
  }
});

test("a proxy's fake IPv6 answer is never connected to: skipped next to a fake IPv4, refused otherwise", async () => {
  for (const address of ["fc00::5", "fd00:6152::9", "fdfe:dcba:9876::4"]) {
    assert.deepEqual(await resolveVerifiedAddresses("api.example.com", async () => [v6(address), v4("198.18.0.244")]), [v4("198.18.0.244")]);
    await assert.rejects(resolveVerifiedAddresses("api.example.com", async () => [v6(address)]), denied("dns-rebinding-denied"), address);
    await assert.rejects(resolveVerifiedAddresses("api.example.com", async () => [v4("93.184.216.34"), v6(address)]), denied("dns-rebinding-denied"), address);
  }
});

test("redirects behind a fake-IP proxy are checked again on every hop", async () => {
  const { get, fetched } = gatewayWith(
    { "api.example.com": [v4("198.18.0.244")], "ok.cdn.example.org": [v4("198.18.0.245")], "lan.cdn.example.org": [v4("192.168.1.1")] },
    {
      "https://api.example.com/ok": "https://ok.cdn.example.org/a",
      "https://api.example.com/lan": "https://lan.cdn.example.org/admin",
      "https://api.example.com/ip": "https://198.18.0.1/",
      "https://api.example.com/local": "http://localhost:11434/api",
      "https://api.example.com/other": "https://evil.example.net/",
    },
  );
  assert.equal(await (await get("https://api.example.com/ok")).text(), "ok");
  await assert.rejects(get("https://api.example.com/lan"), denied("dns-rebinding-denied"));
  await assert.rejects(get("https://api.example.com/ip"), denied("ip-direct-denied"));
  await assert.rejects(get("https://api.example.com/local"), denied("external-to-local-redirect-denied"));
  await assert.rejects(get("https://api.example.com/other"), denied("undeclared-host"));
  assert.equal(fetched.filter((url) => !url.startsWith("https://api.example.com/")).join(), "https://ok.cdn.example.org/a");
});

test("the connection goes to the address that was checked, with the certificate checked against the declared domain", async (t) => {
  const answers = [[v4("198.18.0.244")], [v4("192.168.1.1")]];
  const requests = [];
  t.mock.method(https, "request", (options) => {
    requests.push(options);
    const request = new EventEmitter();
    request.end = () => queueMicrotask(() => request.emit("error", new Error("stop here")));
    return request;
  });
  const gateway = new ControlledNetGateway({ rulesOf: () => ["api.example.com"], useRealTransport: true, lookupImpl: async () => answers.shift() });
  await assert.rejects(gateway.execute({ plugin: "@ann/app", url: "https://api.example.com/v1" }), /stop here/);
  const [options] = requests;
  const connected = await new Promise((resolve) => options.lookup("api.example.com", { all: true }, (_error, list) => resolve(list)));
  assert.deepEqual(connected, [v4("198.18.0.244")]);
  assert.equal(answers.length, 1);
  assert.equal(options.servername, "api.example.com");
  assert.notEqual(options.rejectUnauthorized, false);
});
