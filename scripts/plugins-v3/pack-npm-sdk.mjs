#!/usr/bin/env node
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, posix, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { APP_ENGINE, APP_LATEST_VERSION } from "../../packages/plugin-manifest/src/app/engines.mjs";
import { COSMOKIT_TYPES, CREATE_FUYU_PLUGIN_README, FUYU_PLUGIN_README, MIT_LICENSE, STANDARD_SCHEMA_TYPES } from "./npm-sdk-texts.mjs";
import { copyPluginDocs } from "./sdk-docs.mjs";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const HOST_SOURCES = join(ROOT, "packages", "plugin-base", "src", "host");
const UI_KIT = join(ROOT, "packages", "plugin-base", "src", "client");
const APP_ENGINES = join(ROOT, "packages", "plugin-manifest", "src", "app", "engines.mjs");
export const DEFAULT_OUT_DIR = join(ROOT, "node_modules", ".cache", "npm-sdk");
export const DEFAULT_VERSION = "2.0.0";

const BANNER = "import { createRequire as __fuyuCreateRequire } from 'node:module'; const require = __fuyuCreateRequire(import.meta.url);";
const BARE_RESOLVE = /import\.meta\.resolve\(\s*["'][^."'/][^"']*["']/;
const RELATIVE_URL = /new URL\(\s*["'](\.{1,2}\/[^"']*)["']\s*,\s*import\.meta\.url/g;

const HOST_URL_REWRITES = [
  [/import\.meta\.resolve\("@cordisjs\/hmr"\)/g, 'new URL("./hmr.mjs", import.meta.url).href'],
  [/new URL\("\.\.\/index\.mjs", import\.meta\.url\)/g, 'new URL("./index.mjs", import.meta.url)'],
  [/new URL\("\.\.\/services\.mjs", import\.meta\.url\)/g, 'new URL("./services.mjs", import.meta.url)'],
];

const WORKSPACE_ENTRIES = {
  "@fuyu/plugin-base": "packages/plugin-base/src/index.mjs",
  "@fuyu/plugin-base/services": "packages/plugin-base/src/services.mjs",
  "@fuyu/plugin-base/protocol": "packages/plugin-base/src/protocol.mjs",
  "@fuyu/plugin-base/host": "packages/plugin-base/src/host/index.mjs",
  "@fuyu/plugin-base/diagnosis": "packages/plugin-base/src/diagnosis.mjs",
  "@fuyu/plugin-services": "packages/plugin-services/src/index.mjs",
  "@fuyu/plugin-cli": "packages/plugin-cli/src/index.mjs",
  "@fuyu/plugin-manifest": "packages/plugin-manifest/src/index.mjs",
  "@fuyu/plugin-manifest/names": "packages/plugin-manifest/src/names.mjs",
  "@fuyu/plugin-manifest/app": "packages/plugin-manifest/src/app/engines.mjs",
  "@fuyu/plugin-market": "packages/plugin-market/src/index.mjs",
  "@fuyu/plugin-review": "packages/plugin-review/src/index.mjs",
  "@fuyu/plugin-review/rules": "packages/plugin-review/src/rules.mjs",
  "@fuyu/plugin-view": "packages/plugin-view/src/index.mjs",
  "@fuyu/plugin-view/protocol": "packages/plugin-view/src/protocol.mjs",
  "@fuyu/plugin-view/validate": "packages/plugin-view/src/validate.mjs",
  "@fuyu/plugin-view/capabilities": "packages/plugin-view/src/capabilities.mjs",
  "@fuyu/plugin-view/adapters": "packages/plugin-view/src/adapters.mjs",
};

const TYPE_PACKAGE_TARGETS = {
  cordis: "internal/cordis/index.mjs",
  "@fuyu/plugin-manifest": "internal/plugin-manifest/index.mjs",
  "@fuyu/plugin-manifest/names": "internal/plugin-manifest/names.mjs",
  "@fuyu/plugin-market": "internal/plugin-market/index.mjs",
  "@fuyu/plugin-review": "internal/plugin-review/index.mjs",
  "@fuyu/plugin-view": "internal/plugin-view/index.mjs",
  "@fuyu/plugin-base/services": "internal/plugin-base/services.mjs",
  "@fuyu/plugin-base/diagnosis": "internal/plugin-base/diagnosis.mjs",
};

function loadEsbuild() {
  const req = createRequire(join(ROOT, "packages", "plugin-cli", "package.json"));
  return req("esbuild");
}

function writeText(file, content) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, content);
}

function toPosix(path) {
  return path.split(sep).join("/");
}

function relativeImport(fromFile, toFile) {
  const rel = posix.relative(toPosix(dirname(fromFile)), toPosix(toFile));
  return rel.startsWith(".") ? rel : `./${rel}`;
}

function workspacePlugin() {
  const baseReq = createRequire(join(ROOT, "packages", "plugin-base", "package.json"));
  return {
    name: "fuyu-workspace-resolve",
    setup(build) {
      build.onResolve({ filter: /^virtual:fuyu-plugin-index$/ }, () => ({ path: "index", namespace: "fuyu-virtual-index" }));
      build.onLoad({ filter: /.*/, namespace: "fuyu-virtual-index" }, () => ({
        contents: 'export * from "@fuyu/plugin-base";\nexport * from "@fuyu/plugin-base/services";\nexport * from "@fuyu/plugin-cli";\n',
        resolveDir: join(ROOT, "packages", "plugin-cli", "src"),
        loader: "js",
      }));
      build.onResolve({ filter: /^@fuyu\// }, (args) => {
        const target = WORKSPACE_ENTRIES[args.path];
        if (target) return { path: join(ROOT, target) };
        return undefined;
      });
      build.onResolve({ filter: /^@cordisjs\/hmr$/ }, () => ({ path: baseReq.resolve("@cordisjs/hmr") }));
    },
  };
}

function rewriteHostUrlsPlugin() {
  return {
    name: "fuyu-host-urls",
    setup(build) {
      build.onLoad({ filter: /\.mjs$/ }, (args) => {
        if (relative(HOST_SOURCES, args.path).startsWith("..")) return undefined;
        let contents = readFileSync(args.path, "utf8");
        for (const [pattern, replacement] of HOST_URL_REWRITES) contents = contents.replace(pattern, replacement);
        return { contents, loader: "js" };
      });
    },
  };
}

function appEnginesPlugin() {
  return {
    name: "fuyu-app-engines",
    setup(build) {
      build.onLoad({ filter: /engines\.mjs$/ }, (args) => {
        if (resolve(args.path) !== APP_ENGINES) return undefined;
        return { contents: `export const APP_ENGINE = ${JSON.stringify(APP_ENGINE)};\nexport const APP_LATEST_VERSION = ${JSON.stringify(APP_LATEST_VERSION)};\n`, loader: "js" };
      });
    },
  };
}

function verifyRuntimeUrls(distDir) {
  for (const name of readdirSync(distDir)) {
    if (!name.endsWith(".mjs")) continue;
    const file = join(distDir, name);
    const text = readFileSync(file, "utf8");
    const missing = [...text.matchAll(RELATIVE_URL)].map((match) => match[1]).filter((target) => !existsSync(join(dirname(file), target)));
    const bare = BARE_RESOLVE.exec(text)?.[0];
    if (bare || missing.length) {
      throw new Error(`${name} references unresolved runtime module ${bare ?? missing.join(", ")}`);
    }
  }
}

function walkDts(dir, skipDirs = new Set()) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) return skipDirs.has(entry.name) ? [] : walkDts(full, skipDirs);
    return /\.(d\.mts|d\.ts)$/.test(entry.name) ? [full] : [];
  });
}

function buildTypes(typesDir) {
  writeText(join(typesDir, "internal", "cosmokit.d.mts"), COSMOKIT_TYPES);
  writeText(join(typesDir, "internal", "standard-schema.d.mts"), STANDARD_SCHEMA_TYPES);

  const cordisLib = join(ROOT, "vendor", "cordis", "core", "lib");
  for (const srcFile of walkDts(cordisLib)) {
    const outName = relative(cordisLib, srcFile).replace(/\.d\.ts$/, ".d.mts");
    const dest = join(typesDir, "internal", "cordis", outName);
    const text = readFileSync(srcFile, "utf8")
      .replaceAll("'cosmokit'", `'${relativeImport(dest, join(typesDir, "internal", "cosmokit.mjs"))}'`)
      .replaceAll("'@standard-schema/spec'", `'${relativeImport(dest, join(typesDir, "internal", "standard-schema.mjs"))}'`)
      .replace(/(['"])(\.\.?\/[^'"]+)\.ts\1/g, "$1$2.mjs$1");
    writeText(dest, text);
  }

  const packages = ["plugin-manifest", "plugin-market", "plugin-review", "plugin-view", "plugin-base", "plugin-services", "plugin-cli"];
  for (const pkg of packages) {
    const srcRoot = join(ROOT, "packages", pkg, "src");
    const skip = pkg === "plugin-base" ? new Set(["client"]) : new Set();
    for (const srcFile of walkDts(srcRoot, skip)) {
      const rel = relative(srcRoot, srcFile);
      const dest = join(typesDir, "internal", pkg, rel);
      let text = readFileSync(srcFile, "utf8");
      if (pkg === "plugin-base" && rel === "index.d.mts") {
        const cordisContext = relativeImport(dest, join(typesDir, "internal", "cordis", "context.mjs"));
        text = text
          .replace('export type * from "./services.mjs";', 'export * from "./services.mjs";')
          .replace('declare module "cordis"', `declare module "${cordisContext}"`);
      }
      for (const [specifier, targetRel] of Object.entries(TYPE_PACKAGE_TARGETS)) {
        const replacement = relativeImport(dest, join(typesDir, targetRel));
        text = text.replaceAll(`"${specifier}"`, `"${replacement}"`).replaceAll(`'${specifier}'`, `'${replacement}'`);
      }
      writeText(dest, text);
    }
  }

  const uiDtsDest = join(typesDir, "internal", "plugin-base", "client", "ui.d.mts");
  let uiDtsText = readFileSync(join(UI_KIT, "ui.d.mts"), "utf8");
  for (const [specifier, targetRel] of Object.entries(TYPE_PACKAGE_TARGETS)) {
    const replacement = relativeImport(uiDtsDest, join(typesDir, targetRel));
    uiDtsText = uiDtsText.replaceAll(`"${specifier}"`, `"${replacement}"`).replaceAll(`'${specifier}'`, `'${replacement}'`);
  }
  writeText(uiDtsDest, uiDtsText);

  writeText(join(typesDir, "index.d.mts"), 'export * from "./internal/plugin-base/index.mjs";\nexport * from "./internal/plugin-cli/index.mjs";\n');
  writeText(join(typesDir, "services.d.mts"), 'export * from "./internal/plugin-services/index.mjs";\n');
  writeText(join(typesDir, "eslint.d.mts"), 'export { default } from "./internal/plugin-cli/eslint/index.mjs";\nexport * from "./internal/plugin-cli/eslint/index.mjs";\n');
  writeText(join(typesDir, "protocol.d.mts"), 'export * from "./internal/plugin-base/protocol.mjs";\n');
  writeText(join(typesDir, "view.d.mts"), 'export * from "./internal/plugin-view/index.mjs";\n');
  writeText(join(typesDir, "ui.d.mts"), 'import "./index.mjs";\nexport * from "./internal/plugin-base/client/ui.mjs";\n');
  writeText(join(typesDir, "host.d.mts"), 'import "./index.mjs";\nexport * from "./internal/plugin-base/host/index.mjs";\n');
  writeText(join(typesDir, "testing.d.mts"), 'import "./index.mjs";\nexport * from "./internal/plugin-base/testing/index.mjs";\n');

  for (const file of walkDts(typesDir)) {
    const text = readFileSync(file, "utf8");
    const leak = /(?:from|module)\s+["'](@fuyu\/[^"']+|cordis|cosmokit|@standard-schema\/spec)["']/.exec(text);
    if (leak) throw new Error(`Unresolved internal type specifier ${leak[1]} in ${relative(typesDir, file)}`);
  }
}

function fuyuPluginManifest(version) {
  return {
    name: "fuyu-plugin",
    version,
    description: "SDK, CLI (build, check, pack, dev, sign) and test host for Fuyu plugins",
    keywords: ["fuyu", "plugin", "sdk"],
    license: "MIT",
    type: "module",
    repository: { type: "git", url: "git+https://github.com/TixXin/fuyu.git", directory: "packages/plugin-cli" },
    homepage: "https://github.com/TixXin/fuyu/tree/main/docs/plugins",
    engines: { node: ">=22.15" },
    bin: { "fuyu-plugin": "bin/fuyu-plugin.mjs" },
    exports: {
      ".": { types: "./types/index.d.mts", default: "./dist/index.mjs" },
      "./services": { types: "./types/services.d.mts", default: "./dist/services.mjs" },
      "./eslint": { types: "./types/eslint.d.mts", default: "./dist/eslint.mjs" },
      "./protocol": { types: "./types/protocol.d.mts", default: "./dist/protocol.mjs" },
      "./view": { types: "./types/view.d.mts", default: "./dist/view.mjs" },
      "./ui": { types: "./types/ui.d.mts", default: "./dist/ui.mjs" },
      "./ui.css": "./dist/ui.css",
      "./host": { types: "./types/host.d.mts", default: "./dist/host.mjs" },
      "./testing": { types: "./types/testing.d.mts", default: "./dist/testing.mjs" },
      "./package.json": "./package.json",
    },
    files: ["bin", "dist", "types", "docs", "README.md", "LICENSE", "LICENSE-lucide"],
    dependencies: { esbuild: "0.28.1", react: "^19.1.0", "react-dom": "^19.1.0", ws: "^8.18.0" },
  };
}

function createPluginTemplates() {
  const pkg = JSON.parse(readFileSync(join(ROOT, "packages", "create-plugin", "package.json"), "utf8"));
  return (Array.isArray(pkg.files) ? pkg.files : []).filter((entry) => entry === "template" || entry.startsWith("template-"));
}

function createFuyuPluginManifest(version, templates) {
  return {
    name: "create-fuyu-plugin",
    version,
    description: "Creates a Fuyu plugin project: npm create fuyu-plugin@latest",
    keywords: ["fuyu", "plugin", "create"],
    license: "MIT",
    type: "module",
    repository: { type: "git", url: "git+https://github.com/TixXin/fuyu.git", directory: "packages/create-plugin" },
    homepage: "https://github.com/TixXin/fuyu/tree/main/docs/plugins",
    engines: { node: ">=22.15" },
    bin: { "create-fuyu-plugin": "bin/create-fuyu-plugin.mjs" },
    exports: { ".": { default: "./dist/index.mjs" }, "./package.json": "./package.json" },
    files: ["bin", "dist", ...templates, "README.md", "LICENSE"],
  };
}

export async function packNpmSdk({ outDir = DEFAULT_OUT_DIR, version = DEFAULT_VERSION } = {}) {
  const esbuild = loadEsbuild();
  const rootOut = resolve(outDir);
  const fuyuDir = join(rootOut, "fuyu-plugin");
  const createDir = join(rootOut, "create-fuyu-plugin");
  rmSync(fuyuDir, { recursive: true, force: true });
  rmSync(createDir, { recursive: true, force: true });

  writeText(join(fuyuDir, "package.json"), `${JSON.stringify(fuyuPluginManifest(version), null, 2)}\n`);
  writeText(join(fuyuDir, "LICENSE"), MIT_LICENSE);
  cpSync(join(ROOT, "packages", "plugin-cli", "src", "icon", "LUCIDE-LICENSE"), join(fuyuDir, "LICENSE-lucide"));
  writeText(join(fuyuDir, "README.md"), FUYU_PLUGIN_README);
  copyPluginDocs(join(fuyuDir, "docs"));

  const fuyuBin = join(fuyuDir, "bin", "fuyu-plugin.mjs");
  writeText(
    fuyuBin,
    '#!/usr/bin/env node\nimport { run } from "../dist/index.mjs";\n\nrun(process.argv.slice(2)).then(\n  (code) => {\n    process.exitCode = code;\n  },\n  (error) => {\n    process.stderr.write(`error: ${error instanceof Error ? error.message : String(error)}\\n`);\n    process.exitCode = 1;\n  },\n);\n',
  );
  chmodSync(fuyuBin, 0o755);

  const createTemplates = createPluginTemplates();
  writeText(join(createDir, "package.json"), `${JSON.stringify(createFuyuPluginManifest(version, createTemplates), null, 2)}\n`);
  writeText(join(createDir, "LICENSE"), MIT_LICENSE);
  writeText(join(createDir, "README.md"), CREATE_FUYU_PLUGIN_README);
  for (const template of createTemplates) {
    cpSync(join(ROOT, "packages", "create-plugin", template), join(createDir, template), { recursive: true });
  }

  const createBin = join(createDir, "bin", "create-fuyu-plugin.mjs");
  writeText(
    createBin,
    '#!/usr/bin/env node\nimport { main } from "../dist/index.mjs";\n\nmain().then(\n  (code) => {\n    process.exitCode = code;\n  },\n  (error) => {\n    console.error(`error: ${error?.message ?? error}`);\n    process.exitCode = 1;\n  },\n);\n',
  );
  chmodSync(createBin, 0o755);

  await Promise.all([
    esbuild.build({
      absWorkingDir: join(ROOT, "packages", "plugin-base"),
      entryPoints: [
        { out: "index", in: "virtual:fuyu-plugin-index" },
        { out: "protocol", in: "./src/protocol.mjs" },
        { out: "host", in: "./src/host/index.mjs" },
        { out: "testing", in: "./src/testing/index.mjs" },
        { out: "host-main", in: "./src/host/main.mjs" },
        { out: "worker-child", in: "./src/host/worker-child.mjs" },
        { out: "plugins-file", in: "./src/host/plugins-file.mjs" },
        { out: "client-only", in: "./src/host/client-only.mjs" },
        { out: "hmr", in: "@cordisjs/hmr" },
        { out: "eslint", in: join(ROOT, "packages", "plugin-cli", "src", "eslint", "index.mjs") },
      ],
      outdir: join(fuyuDir, "dist"),
      bundle: true,
      splitting: true,
      format: "esm",
      platform: "node",
      target: "node22.15",
      outExtension: { ".js": ".mjs" },
      chunkNames: "chunk-[hash]",
      banner: { js: BANNER },
      external: ["esbuild", "ws", "bufferutil", "utf-8-validate"],
      plugins: [workspacePlugin(), appEnginesPlugin(), rewriteHostUrlsPlugin()],
      legalComments: "none",
      logLevel: "warning",
    }),
    ...[
      ["plugin-services", "services.mjs"],
      ["plugin-view", "view.mjs"],
    ].map(([pkg, out]) =>
      esbuild.build({
        absWorkingDir: join(ROOT, "packages", pkg),
        entryPoints: [join(ROOT, "packages", pkg, "src", "index.mjs")],
        outfile: join(fuyuDir, "dist", out),
        bundle: true,
        format: "esm",
        platform: "neutral",
        target: "es2022",
        plugins: [workspacePlugin()],
        legalComments: "none",
        logLevel: "warning",
      }),
    ),
    ...["ui.mjs", "ui.css"].map((name) =>
      esbuild.build({
        entryPoints: [join(UI_KIT, name)],
        outfile: join(fuyuDir, "dist", name),
        bundle: true,
        format: "esm",
        platform: "neutral",
        target: "es2022",
        external: ["react", "react/*", "react-dom", "react-dom/*"],
        legalComments: "none",
        logLevel: "warning",
      }),
    ),
    esbuild.build({
      absWorkingDir: join(ROOT, "packages", "create-plugin"),
      entryPoints: [join(ROOT, "packages", "create-plugin", "src", "index.mjs")],
      outfile: join(createDir, "dist", "index.mjs"),
      bundle: true,
      format: "esm",
      platform: "node",
      target: "node22.15",
      plugins: [workspacePlugin(), appEnginesPlugin()],
      legalComments: "none",
      logLevel: "warning",
    }),
  ]);

  verifyRuntimeUrls(join(fuyuDir, "dist"));
  buildTypes(join(fuyuDir, "types"));

  return { outDir: rootOut, version, fuyuDir, createDir };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const { values } = parseArgs({
    options: {
      out: { type: "string" },
      version: { type: "string", default: DEFAULT_VERSION },
    },
  });
  const built = await packNpmSdk({
    outDir: values.out ? resolve(values.out) : DEFAULT_OUT_DIR,
    version: values.version,
  });
  console.log(`packed fuyu-plugin@${built.version} and create-fuyu-plugin@${built.version} in ${relative(process.cwd(), built.outDir) || "."}`);
}
