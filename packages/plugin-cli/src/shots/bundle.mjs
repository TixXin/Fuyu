import * as esbuild from "esbuild";
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { ASSET_LOADERS, resolveServicesFallback, uiKitFiles } from "../bundle.mjs";
import { SOURCE_EXTENSIONS } from "../entries.mjs";
import { BuildError } from "../errors.mjs";
import { CORE_JS } from "./core.mjs";
import { MAIN_JS, preludeJs, uiKitJs } from "./harness.mjs";
import { TRY_JS } from "./try.mjs";

export const SAMPLE_DIR = "shots";
export const SAMPLE_NAME = "sample";
const SAMPLE_EXTENSIONS = [...SOURCE_EXTENSIONS, ".json"];
const REACT = /^react(?:-dom)?(?:\/.*)?$/;
const SERVICES = /^(?:@fuyu\/plugin-services|fuyu-plugin\/services|@fuyu\/plugin-base\/services)$/;
const UI = /^(?:fuyu-plugin\/ui|@fuyu\/plugin-base\/client\/ui)$/;
const asImport = (file) => JSON.stringify(file.replaceAll("\\", "/"));
const MODES = Object.freeze({
  shots: { main: MAIN_JS, live: false, board: false, failed: "the screenshot page failed to build" },
  try: { main: TRY_JS, live: true, board: false, failed: "the island preview failed to build" },
  preview: { main: TRY_JS, live: true, board: true, failed: "the island preview failed to build" },
  matrix: { main: TRY_JS, live: false, board: true, failed: "the matrix page failed to build" },
});
const EMPTY = { path: "empty", namespace: "fuyu-shots" };

function uiModule(dir) {
  const kit = uiKitFiles();
  if (!kit) return { errors: [{ text: "this fuyu-plugin has no fuyu-plugin/ui; update fuyu-plugin" }] };
  const contents = uiKitJs({ css: asImport(kit.css), js: asImport(kit.js) });
  return { contents, loader: "js", resolveDir: dir };
}

export function findSample(dir) {
  const found = SAMPLE_EXTENSIONS.map((extension) => join(dir, SAMPLE_DIR, `${SAMPLE_NAME}${extension}`)).filter((file) => existsSync(file));
  if (found.length > 1) throw new BuildError(`more than one sample file in ${SAMPLE_DIR}/: keep one of ${found.map((file) => file.slice(dir.length + 1)).join(", ")}`);
  return found[0] ?? null;
}

function reactRoot(dir) {
  const has = (base) => {
    try {
      const require = createRequire(join(base, "package.json"));
      require.resolve("react/package.json");
      require.resolve("react-dom/package.json");
      return true;
    } catch {
      return false;
    }
  };
  if (has(dir)) return dir;
  const own = dirname(import.meta.dirname);
  if (has(own)) return own;
  throw new BuildError("shots needs react and react-dom to render the plugin's components; install them in the plugin project: npm install --save-dev react react-dom");
}

function shotsPlugin({ dir, client, settings, pluginWindow, sample, live, board, plugin }) {
  const base = reactRoot(dir);
  return {
    name: "fuyu-shots",
    setup(build) {
      build.onResolve({ filter: /^fuyu-shots:/ }, (args) => {
        if (args.path === "fuyu-shots:client") return client ? { path: client } : EMPTY;
        if (args.path === "fuyu-shots:settings") return settings ? { path: settings } : EMPTY;
        if (args.path === "fuyu-shots:window") return pluginWindow ? { path: pluginWindow } : EMPTY;
        if (args.path === "fuyu-shots:sample" && sample) return { path: sample };
        return { path: args.path.slice("fuyu-shots:".length), namespace: "fuyu-shots" };
      });
      build.onLoad({ filter: /.*/, namespace: "fuyu-shots" }, (args) => {
        if (args.path === "prelude") return { contents: preludeJs({ live, board, island: Boolean(client), settings: Boolean(settings), pluginWindow: Boolean(pluginWindow), plugin }), loader: "js", resolveDir: dir };
        if (args.path === "empty") return { contents: "export default null;\n", loader: "js" };
        if (args.path === "core") return { contents: CORE_JS, loader: "js", resolveDir: dir };
        if (args.path === "sample") return { contents: "export default {};\n", loader: "js" };
        if (args.path === "ui") return uiModule(dir);
        return { errors: [{ text: `unknown module fuyu-shots:${args.path}` }] };
      });
      build.onResolve({ filter: REACT }, (args) => {
        if (args.pluginData?.fuyuShots) return undefined;
        return build.resolve(args.path, { resolveDir: base, kind: args.kind, pluginData: { fuyuShots: true } });
      });
      build.onResolve({ filter: SERVICES }, (args) => resolveServicesFallback(dir, args.path));
      build.onResolve({ filter: UI }, () => ({ path: "ui", namespace: "fuyu-shots" }));
    },
  };
}

function issuesOf(messages) {
  return messages.map((message) => ({ file: message.location?.file, line: message.location?.line, column: message.location ? message.location.column + 1 : undefined, message: message.text, code: "esbuild" }));
}

export async function bundleShots({ dir, client, settings = null, pluginWindow = null, sample, plugin = "", target = "es2022", mode = "shots" }) {
  if (!Object.hasOwn(MODES, mode)) throw new BuildError(`unknown page mode ${mode}`);
  const { main, live, board, failed } = MODES[mode];
  let result;
  try {
    result = await esbuild.build({
      absWorkingDir: dir,
      bundle: true,
      format: "iife",
      platform: "browser",
      target,
      write: false,
      outdir: join(dir, "fuyu-shots-out"),
      logLevel: "silent",
      charset: "utf8",
      sourcemap: false,
      minify: live,
      tsconfigRaw: {},
      jsx: "automatic",
      loader: ASSET_LOADERS,
      define: { "process.env.NODE_ENV": '"production"' },
      stdin: { contents: main, resolveDir: dir, sourcefile: `fuyu-${mode}-main.js`, loader: "js" },
      plugins: [shotsPlugin({ dir, client, settings: board ? settings : null, pluginWindow: board ? pluginWindow : null, sample, live, board, plugin })],
    });
  } catch (error) {
    if (Array.isArray(error?.errors)) throw new BuildError(failed, issuesOf(error.errors));
    throw error;
  }
  return {
    js: result.outputFiles.find((file) => file.path.endsWith(".js"))?.text ?? "",
    css: result.outputFiles.find((file) => file.path.endsWith(".css"))?.text ?? "",
    warnings: issuesOf(result.warnings),
  };
}
