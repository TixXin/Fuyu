import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import { fontScaleCssPlugin } from "../../../scripts/vite/font-scale.mjs";
import { createLeafChunker } from "../../../scripts/vite/leaf-chunks.mjs";
import { releaseDatesPlugin } from "../../../scripts/vite/release-dates.mjs";
import { createWatchIgnored } from "../../../scripts/vite/watch-ignored.mjs";

const ENTRY = "src/desktop/ui/index.html";
const OUT_DIR = "src/desktop/ui/dist";

function desktopEntryPlugin(): Plugin {
  return {
    name: "fuyu-desktop-entry",
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        const request = req as { url?: string };
        const url = request.url ?? "/";
        const query = url.indexOf("?");
        const pathname = query === -1 ? url : url.slice(0, query);
        if (pathname === "/" || pathname === "/index.html") request.url = `/${ENTRY}${query === -1 ? "" : url.slice(query)}`;
        next();
      });
    },
    generateBundle: {
      order: "post",
      handler(_options, bundle) {
        const page = bundle[ENTRY];
        if (!page) return;
        delete bundle[ENTRY];
        page.fileName = "index.html";
        bundle["index.html"] = page;
      },
    },
  };
}

const VIRTUAL_DEV_I18N_ID = "\0fuyu-empty-dev-i18n";
const VIRTUAL_PROD_TRANSLATIONS_ID = "\0fuyu-empty-translations";

function stripDevI18nPlugin() {
  return {
    name: "fuyu-strip-dev-i18n",
    apply: "build" as const,
    enforce: "pre" as const,
    async resolveId(source: string, importer: string | undefined, options: { attributes?: Record<string, string>; custom?: Record<string, unknown>; isEntry?: boolean }) {
      if (!importer || importer.startsWith("\0")) return null;
      const resolved = await this.resolve(source, importer, { ...options, skipSelf: true });
      const cleanId = resolved?.id.split("?")[0].replace(/\\/g, "/");
      if (cleanId?.endsWith("/src/desktop/ui/i18n/devFallback.ts")) return VIRTUAL_DEV_I18N_ID;
      if (cleanId?.endsWith("/src/desktop/ui/i18n/translations.ts")) return VIRTUAL_PROD_TRANSLATIONS_ID;
      return null;
    },
    load(id: string) {
      if (id === VIRTUAL_DEV_I18N_ID) return "export const devTranslations = undefined;";
      if (id === VIRTUAL_PROD_TRANSLATIONS_ID) return "export const TRANSLATIONS = {};";
      return null;
    },
  };
}

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;
const leafChunkFor = createLeafChunker();

export default defineConfig(async () => ({
  plugins: [desktopEntryPlugin(), stripDevI18nPlugin(), fontScaleCssPlugin(), react(), releaseDatesPlugin()],

  optimizeDeps: {
    entries: [ENTRY, "tests/regression/**/*.html", "scripts/island-lab/index.html"],
  },

  build: {
    outDir: OUT_DIR,
    rollupOptions: {
      input: ENTRY,
      output: {
        manualChunks(id) {
          const clean = id.replace(/\\/g, "/");
          if (
            clean.includes("/src/desktop/ui/i18n/sections/") &&
            !clean.includes("/src/desktop/ui/i18n/sections/settings/") &&
            !clean.endsWith("/src/desktop/ui/i18n/sections/onboarding.ts") &&
            !clean.endsWith("/src/desktop/ui/i18n/sections/screenshot.ts") &&
            !clean.endsWith("/src/desktop/ui/i18n/sections/common.ts")
          ) {
            return "i18n-core";
          }
          return leafChunkFor(clean);
        },
      },
    },
  },

  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: {
      overlay: false,
      ...(host ? { protocol: "ws", host, port: 1421 } : {}),
    },
    watch: {
      ignored: [createWatchIgnored()],
    },
  },
}));
