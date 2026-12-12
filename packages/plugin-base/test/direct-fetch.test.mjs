import assert from "node:assert/strict";
import dc from "node:diagnostics_channel";
import http from "node:http";
import test from "node:test";
import zlib from "node:zlib";
import { createDirectFetch } from "../src/host/direct-fetch.mjs";

function serve(handler) {
  const server = http.createServer(handler);
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve({ server, base: `http://127.0.0.1:${server.address().port}` })));
}

function close(server) {
  server.closeAllConnections?.();
  return new Promise((resolve) => server.close(() => resolve()));
}

const unexpected = () => {
  throw new Error("the fallback fetch must not be used for http(s)");
};

test("direct fetch never goes through undici, decodes gzip and streams the body", async () => {
  const undiciRequests = [];
  const onUndici = (message) => undiciRequests.push(message);
  dc.subscribe("undici:request:create", onUndici);
  const { server, base } = await serve((req, res) => {
    assert.match(req.headers["accept-encoding"], /gzip/);
    res.writeHead(200, { "content-type": "application/json", "content-encoding": "gzip" });
    res.end(zlib.gzipSync(JSON.stringify({ city: "上海", ua: req.headers["user-agent"] })));
  });
  try {
    const response = await createDirectFetch(unexpected)(`${base}/weather`);
    assert.equal(response.status, 200);
    assert.equal(response.url, `${base}/weather`);
    assert.ok(response.body instanceof ReadableStream);
    assert.deepEqual(await response.json(), { city: "上海", ua: "Fuyu" });
    assert.equal(undiciRequests.length, 0);
  } finally {
    dc.unsubscribe("undici:request:create", onUndici);
    await close(server);
  }
});

test("a 302 after a POST turns into a GET without the body, and credentials stay on the first origin", async () => {
  const other = await serve((req, res) => {
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({ method: req.method, auth: req.headers.authorization ?? null, length: req.headers["content-length"] ?? null }));
  });
  const first = await serve((req, res) => {
    req.resume();
    req.on("end", () => {
      res.writeHead(302, { location: `${other.base}/landed` });
      res.end();
    });
  });
  try {
    const response = await createDirectFetch(unexpected)(`${first.base}/login`, { method: "POST", body: "a=1", headers: { authorization: "Bearer x" } });
    assert.equal(response.redirected, true);
    assert.equal(response.url, `${other.base}/landed`);
    assert.deepEqual(await response.json(), { method: "GET", auth: null, length: null });
  } finally {
    await close(first.server);
    await close(other.server);
  }
});

test("redirect: manual hands back the 3xx and redirect: error rejects", async () => {
  const { server, base } = await serve((req, res) => {
    res.writeHead(301, { location: "/elsewhere" });
    res.end();
  });
  try {
    const fetchDirect = createDirectFetch(unexpected);
    const manual = await fetchDirect(`${base}/old`, { redirect: "manual" });
    assert.equal(manual.status, 301);
    assert.equal(manual.headers.get("location"), "/elsewhere");
    await assert.rejects(fetchDirect(`${base}/old`, { redirect: "error" }), TypeError);
  } finally {
    await close(server);
  }
});

test("HEAD and 204 answers have no body, and a POST sends its body with a length", async () => {
  const seen = [];
  const { server, base } = await serve((req, res) => {
    const chunks = [];
    req.on("data", (chunk) => chunks.push(chunk));
    req.on("end", () => {
      seen.push({ method: req.method, body: Buffer.concat(chunks).toString(), type: req.headers["content-type"] ?? null });
      res.writeHead(req.method === "POST" ? 204 : 200, { "content-length": "5" });
      res.end(req.method === "HEAD" ? undefined : req.method === "POST" ? undefined : "hello");
    });
  });
  try {
    const fetchDirect = createDirectFetch(unexpected);
    const head = await fetchDirect(`${base}/x`, { method: "HEAD" });
    assert.equal(head.body, null);
    const posted = await fetchDirect(`${base}/x`, { method: "POST", body: new URLSearchParams({ q: "1" }) });
    assert.equal(posted.status, 204);
    assert.equal(posted.body, null);
    assert.deepEqual(seen, [
      { method: "HEAD", body: "", type: null },
      { method: "POST", body: "q=1", type: "application/x-www-form-urlencoded;charset=UTF-8" },
    ]);
  } finally {
    await close(server);
  }
});

test("aborting rejects with the signal's reason, before and during the response", async () => {
  const { server, base } = await serve((req, res) => {
    res.writeHead(200, { "content-type": "text/plain" });
    res.write("partial");
  });
  try {
    const fetchDirect = createDirectFetch(unexpected);
    await assert.rejects(fetchDirect(`${base}/slow`, { signal: AbortSignal.abort() }), { name: "AbortError" });
    const controller = new AbortController();
    const response = await fetchDirect(`${base}/slow`, { signal: controller.signal });
    const reading = response.text();
    controller.abort();
    await assert.rejects(reading, { name: "AbortError" });
  } finally {
    await close(server);
  }
});

test("a refused connection is a TypeError with the cause, like fetch", async () => {
  const { server, base } = await serve(() => {});
  await close(server);
  await assert.rejects(createDirectFetch(unexpected)(`${base}/gone`), (error) => error instanceof TypeError && error.message === "fetch failed" && error.cause?.code === "ECONNREFUSED");
});

test("schemes other than http(s) go to the fallback fetch", async () => {
  const calls = [];
  const fetchDirect = createDirectFetch(async (input) => {
    calls.push(String(input));
    return new Response("fallback");
  });
  assert.equal(await (await fetchDirect("data:text/plain,hi")).text(), "fallback");
  assert.deepEqual(calls, ["data:text/plain,hi"]);
});
