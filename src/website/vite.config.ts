import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { resolve } from "node:path";

const docsAssetsDir = resolve(__dirname, "../../docs/assets");

export default defineConfig({
  root: resolve(__dirname),
  base: "./",
  plugins: [react()],
  resolve: {
    alias: {
      "@": resolve(__dirname, "src"),
      "@brands": resolve(__dirname, "../desktop/ui/assets/brands"),
      "@sounds": resolve(__dirname, "../desktop/ui/assets/sounds/thumb-piano"),
      "@docs-assets": docsAssetsDir,
    },
  },
  server: {
    port: 4173,
    host: "127.0.0.1",
    fs: {
      allow: [resolve(__dirname, "../..")],
    },
  },
  build: {
    outDir: resolve(__dirname, "dist"),
    emptyOutDir: true,
    target: "es2020",
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        privacy: resolve(__dirname, "privacy/index.html"),
      },
    },
  },
});
