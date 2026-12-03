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

export async function servePreview(dir, options = {}) {
  let current = await previewHtml(dir, options);
  const clients = new Set();
  const server = createServer((request, response) => {
    const path = new URL(request.url ?? "/", "http://127.0.0.1").pathname;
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
    async close() {
      clearTimeout(timer);
      for (const watcher of watchers) watcher.close();
      for (const client of clients) client.end();
      await new Promise((done) => server.close(done));
      await queue;
    },
  };
}
