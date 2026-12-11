import { existsSync, watch } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { previewHtml } from "../preview.mjs";

export const WATCHED = Object.freeze(["src", "shots", "assets", "screenshots", "package.json", "README.md", "README.zh-CN.md", "README.en.md"]);
const RELOAD = '<script>new EventSource("/events").onmessage = () => location.reload();</script>';

function listen(server, port) {
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => {
      server.off("error", reject);
      resolve(server.address().port);
    });
  });
}

const CORS = { "access-control-allow-origin": "*", "cache-control": "no-store" };

function readBody(request) {
  return new Promise((resolve, reject) => {
    let text = "";
    request.setEncoding("utf8");
    request.on("data", (chunk) => {
      text += chunk;
    });
    request.on("end", () => resolve(text));
    request.on("error", reject);
  });
}

async function answerCall(session, request, response) {
  const send = (status, value) => response.writeHead(status, { ...CORS, "content-type": "application/json" }).end(JSON.stringify(value));
  if (!session) return send(503, { error: { code: "not-ready", message: "the plugin host is not running; see the terminal" } });
  try {
    const { window, method, params } = JSON.parse(await readBody(request));
    send(200, { result: (await session.call(window, method, params)) ?? null });
  } catch (error) {
    send(200, { error: { code: typeof error?.code === "string" ? error.code : "failed", message: String(error?.message ?? error) } });
  }
}

export async function servePreview(dir, options = {}) {
  let current = await previewHtml(dir, options);
  const clients = new Set();
  const hostClients = new Set();
  let session = null;
  let closed = false;
  const startHost = async () => {
    if (!options.host || closed) return;
    const previous = session;
    session = null;
    await previous?.stop();
    try {
      const { startPreviewHost } = await import("./host.mjs");
      session = await startPreviewHost(current.root, { onLog: options.onHostLog, onStatus: options.onHostStatus });
      session.subscribe((message) => {
        for (const client of hostClients) client.write(`data: ${JSON.stringify(message)}\n\n`);
      });
    } catch (error) {
      options.onError?.(error);
    }
  };
  await startHost();
  const server = createServer((request, response) => {
    const path = new URL(request.url ?? "/", "http://127.0.0.1").pathname;
    if (options.host && path === "/host/call" && request.method === "POST") return void answerCall(session, request, response);
    if (options.host && path === "/host/events") {
      response.writeHead(200, { ...CORS, "content-type": "text/event-stream", connection: "keep-alive" });
      response.write(": ready\n\n");
      hostClients.add(response);
      request.on("close", () => hostClients.delete(response));
      return;
    }
    if (path === "/events") {
      response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-store", connection: "keep-alive" });
      response.write(": ready\n\n");
      clients.add(response);
      request.on("close", () => clients.delete(response));
      return;
    }
    if (path !== "/") {
      response.writeHead(404, { "content-type": "text/plain" }).end("not found");
      return;
    }
    response.writeHead(200, { "content-type": "text/html; charset=utf-8", "cache-control": "no-store" });
    response.end(current.html.replace("</body>", `${RELOAD}</body>`));
  });
  const port = await listen(server, options.port ?? 0);
  let timer = null;
  let queue = Promise.resolve();
  const rebuild = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      queue = queue.then(async () => {
        try {
          current = await previewHtml(dir, options);
        } catch (error) {
          options.onError?.(error);
          return;
        }
        await startHost();
        options.onRebuild?.(current);
        for (const client of clients) client.write("data: reload\n\n");
      });
    }, options.debounceMs ?? 150);
  };
  const watchers = [];
  for (const name of WATCHED) {
    const path = join(current.root, name);
    if (!existsSync(path)) continue;
    try {
      watchers.push(watch(path, { recursive: true }, rebuild));
    } catch {
      watchers.push(watch(path, rebuild));
    }
  }
  return {
    url: `http://127.0.0.1:${port}/`,
    get current() {
      return current;
    },
    get host() {
      return session;
    },
    async close() {
      closed = true;
      clearTimeout(timer);
      for (const watcher of watchers) watcher.close();
      for (const client of clients) client.end();
      for (const client of hostClients) client.end();
      await new Promise((done) => server.close(done));
      await queue;
      await session?.stop();
      session = null;
    },
  };
}
