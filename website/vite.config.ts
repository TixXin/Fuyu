import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { createReadStream, existsSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import type { IncomingMessage, ServerResponse } from "node:http";

const docsAssetsDir = resolve(__dirname, "../docs/assets");

function servePromoMedia(): Plugin {
  const handler = (req: IncomingMessage, res: ServerResponse, next: () => void) => {
    const url = req.url?.split("?")[0] ?? "";
    if (!url.startsWith("/promo/")) return next();
    const file = url.slice("/promo/".length);
    if (!/^promo-[a-z0-9-]+\.mp4$/i.test(file)) return next();
    const full = join(docsAssetsDir, file);
    if (!existsSync(full)) return next();
    const stat = statSync(full);
    const range = req.headers.range;
    if (range) {
      const [startRaw, endRaw] = range.replace(/bytes=/, "").split("-");
      const start = Number.parseInt(startRaw, 10) || 0;
      const end = endRaw ? Math.min(Number.parseInt(endRaw, 10), stat.size - 1) : stat.size - 1;
      res.writeHead(206, {
        "Content-Range": `bytes ${start}-${end}/${stat.size}`,
        "Accept-Ranges": "bytes",
        "Content-Length": end - start + 1,
        "Content-Type": "video/mp4",
      });
      createReadStream(full, { start, end }).pipe(res);
      return;
    }
    res.writeHead(200, {
      "Content-Length": stat.size,
      "Content-Type": "video/mp4",
      "Accept-Ranges": "bytes",
    });
    createReadStream(full).pipe(res);
  };

  return {
    name: "fuyu-promo-media",
    configureServer(server) {
      server.middlewares.use(handler);
    },
    configurePreviewServer(server) {
      server.middlewares.use(handler);
    },
  };
}

export default defineConfig({
  root: resolve(__dirname),
  base: "./",
  plugins: [react(), servePromoMedia()],
  resolve: {
    alias: {
      "@": resolve(__dirname, "src"),
      "@brands": resolve(__dirname, "../src/assets/brands"),
      "@docs-assets": docsAssetsDir,
    },
  },
  server: {
    port: 4173,
    host: "127.0.0.1",
    fs: {
      allow: [resolve(__dirname, "..")],
    },
  },
  build: {
    outDir: resolve(__dirname, "dist"),
    emptyOutDir: true,
    target: "es2020",
  },
});
