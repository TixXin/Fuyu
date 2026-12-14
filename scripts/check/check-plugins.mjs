import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { pluginTokensCss, SLOT_THEME, SLOT_THEME_SET } from "../../packages/plugin-base/src/tokens.mjs";

const COLOR_PROPERTY = /^(color|background(-(color|image))?|border(-(top|right|bottom|left|inline|block))?(-color)?|outline(-color)?|fill|stroke|caret-color|text-decoration-color|column-rule-color|accent-color|box-shadow|text-shadow)$/;
const COLOR_LITERAL = /#[0-9a-f]{3,8}\b|\brgba?\(\s*[0-9.]+\s*[, ]\s*[0-9.]+|\bhsla?\(\s*[0-9.]+|\b(?:white|black)\b/gi;
const LOCAL_STORAGE_LOCALE = /\blocalStorage\b[^\n;]*["'`]fuyu-locale["'`]/;
const TOP_LEVEL_STATIC_NAV_LOCALE = /^\s*export\s+const\s+\w+\s*=\s*[^\n;]*\bnavigator\.language\b/m;
const LOCALE_CONSUMPTION = /\bctx\.locale\b|\busePluginLocale\b|\bcreatePluginLocaleClient\b/;

function stripComments(source) {
  return source.replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
}

function stripValidLightDark(value, line, file, problems) {
  let out = "";
  let index = 0;
  const lower = value.toLowerCase();
  while (index < value.length) {
    const start = lower.indexOf("light-dark(", index);
    if (start === -1) {
      out += value.slice(index);
      break;
    }
    out += value.slice(index, start);
    let depth = 1;
    let cursor = start + "light-dark(".length;
    let comma = -1;
    while (cursor < value.length && depth > 0) {
      const ch = value[cursor];
      if (ch === "(") depth += 1;
      else if (ch === ")") depth -= 1;
      else if (ch === "," && depth === 1 && comma === -1) comma = cursor;
      cursor += 1;
    }
    if (depth !== 0 || comma === -1) {
      out += value.slice(start, cursor);
      index = cursor;
      continue;
    }
    const light = value.slice(start + "light-dark(".length, comma).trim();
    const dark = value.slice(comma + 1, cursor - 1).trim();
    if (!light || !dark) {
      problems.push(`${file}:${line}  incomplete light-dark() declaration`);
    } else if (light.toLowerCase() === dark.toLowerCase()) {
      problems.push(`${file}:${line}  light-dark(${light}, ${dark}) uses identical light and dark values; use a theme token or distinct light/dark colors`);
    }
    out += "light-dark()";
    index = cursor;
  }
  return out;
}

export function checkPluginCss(
  source,
  {
    file,
    allowedTokens = SLOT_THEME_SET,
    ownProperties = new Set(),
    allowMotion = false,
    forbidVisibleScrollbar = !/(?:^|\/)settings[^/]*\.css$/i.test(file ?? ""),
  } = {},
) {
  const problems = [];
  const code = stripComments(source);
  const lines = code.split(/\r?\n/);

  lines.forEach((line, idx) => {
    if (/@media\b[^{]*prefers-color-scheme\b/i.test(line)) {
      problems.push(`${file}:${idx + 1}  do not use @media (prefers-color-scheme); follow Fuyu's island theme via --fuyu-plugin-* tokens or light-dark()`);
    }
  });

  const selectors = [];
  const webkitScrollbarFrames = [];
  let selector = "";
  let line = 1;
  let declaration = "";
  let declarationLine = 1;
  let sawDarkScheme = false;
  let sawLightSchemeOverride = false;
  let usesThemeToken = false;

  const flush = () => {
    const match = declaration.match(/^\s*([a-z-]+)\s*:([\s\S]*)$/i);
    declaration = "";
    if (!match) return;
    const prop = match[1].trim().toLowerCase();
    const rawValue = match[2].trim();
    const inLightSelector = selectors.some((s) => /island-light|data-theme\s*=\s*["']?light/i.test(s));

    const currentFrame = webkitScrollbarFrames[webkitScrollbarFrames.length - 1];
    if (currentFrame && prop === "display" && rawValue.toLowerCase().replace(/\s*!important\s*$/, "").trim() === "none") {
      currentFrame.hidesScrollbar = true;
    }

    if (forbidVisibleScrollbar) {
      if (prop === "scrollbar-width") {
        const normalized = rawValue.toLowerCase().replace(/\s*!important\s*$/, "").trim();
        if (normalized !== "none") {
          problems.push(`${file}:${declarationLine}  visible scrollbar "${prop}: ${rawValue}" is forbidden on island panels (use "scrollbar-width: none" and "::-webkit-scrollbar { display: none; }", see docs/design/panel-layout.md)`);
        }
      } else if (prop === "scrollbar-color") {
        problems.push(`${file}:${declarationLine}  visible scrollbar styling "${prop}: ${rawValue}" is forbidden on island panels (see docs/design/panel-layout.md)`);
      }
    }

    for (const [, token] of rawValue.matchAll(/var\(\s*(--[\w-]+)/g)) {
      if (allowedTokens.has(token)) {
        usesThemeToken = true;
      } else if (ownProperties.has(token)) {
        continue;
      } else if (allowMotion && token.startsWith("--motion-")) {
        continue;
      } else {
        problems.push(`${file}:${declarationLine}  disallowed CSS variable ${token} (use --fuyu-plugin-* tokens or plugin-local variables)`);
      }
    }

    if (prop === "color-scheme") {
      const normalized = rawValue.toLowerCase().replace(/\s+/g, " ");
      if (normalized === "light dark" || normalized === "dark light") {
        problems.push(`${file}:${declarationLine}  avoid "color-scheme: ${normalized}" (follows OS instead of Fuyu's island theme; inherit from .plugin-slot)`);
      } else if (normalized === "dark" && !inLightSelector) {
        sawDarkScheme = true;
      } else if (normalized === "light" && inLightSelector) {
        sawLightSchemeOverride = true;
      }
      return;
    }

    if (prop.startsWith("--") || COLOR_PROPERTY.test(prop)) {
      if (inLightSelector) return;
      const scrubbed = stripValidLightDark(rawValue, declarationLine, file, problems);
      COLOR_LITERAL.lastIndex = 0;
      if (COLOR_LITERAL.test(scrubbed)) {
        problems.push(`${file}:${declarationLine}  bare color literal in "${prop}: ${rawValue}" (use --fuyu-plugin-* tokens or distinct light-dark())`);
      }
    }
  };

  for (const char of code) {
    if (char === "{") {
      const trimmed = selector.trim();
      selectors.push(trimmed);
      const hasWebkitPart = /::-webkit-scrollbar-(?:thumb|track|button|corner)\b/i.test(trimmed);
      const hasWebkitRoot = !hasWebkitPart && /::-webkit-scrollbar\b/i.test(trimmed);
      webkitScrollbarFrames.push({ selector: trimmed, line, hasWebkitPart, hasWebkitRoot, hidesScrollbar: false });
      selector = "";
      declaration = "";
    } else if (char === "}") {
      flush();
      selectors.pop();
      const frame = webkitScrollbarFrames.pop();
      if (forbidVisibleScrollbar && frame) {
        if (frame.hasWebkitPart) {
          problems.push(`${file}:${frame.line}  visible webkit scrollbar styling "${frame.selector}" is forbidden on island panels (see docs/design/panel-layout.md)`);
        } else if (frame.hasWebkitRoot && !frame.hidesScrollbar) {
          problems.push(`${file}:${frame.line}  "::-webkit-scrollbar" on island panels must hide the scrollbar with "display: none;" (see docs/design/panel-layout.md)`);
        }
      }
      selector = "";
    } else if (char === ";") {
      if (selectors.length > 0) flush();
      selector = "";
    } else if (selectors.length > 0) {
      if (!declaration.trim()) declarationLine = line;
      declaration += char;
      selector += char;
    } else {
      selector += char;
    }
    if (char === "\n") line += 1;
  }

  if (sawDarkScheme && !sawLightSchemeOverride) {
    problems.push(`${file}: sets "color-scheme: dark" without a matching .island-light / [data-theme="light"] "color-scheme: light" override`);
  }

  return { problems, usesThemeToken };
}

export function checkPluginLocaleSources(files, { label, hasClientUi = true, manifest = null } = {}) {
  const problems = [];
  if (manifest && typeof manifest === "object") {
    const fuyu = manifest.fuyu;
    for (const field of ["displayName", "description"]) {
      const map = fuyu?.[field];
      for (const locale of ["zh-CN", "en"]) {
        if (typeof map?.[locale] !== "string" || map[locale].trim() === "") {
          problems.push(`${label}: package.json missing non-empty fuyu.${field}.${locale}`);
        }
      }
    }
  }
  if (!hasClientUi) return problems;

  let consumesLocale = false;
  for (const { file, content } of files) {
    if (LOCALE_CONSUMPTION.test(content)) consumesLocale = true;
    if (LOCAL_STORAGE_LOCALE.test(content)) {
      problems.push(`${file}: do not read localStorage["fuyu-locale"] directly; use ctx.locale`);
    }
    if (TOP_LEVEL_STATIC_NAV_LOCALE.test(content)) {
      problems.push(`${file}: do not export static module-level text derived from navigator.language; read ctx.locale reactively`);
    }
  }
  if (!consumesLocale) {
    problems.push(`${label}: client UI plugin must read ctx.locale (or usePluginLocale / createPluginLocaleClient) to follow app language`);
  }
  return problems;
}

function walkFiles(dir, exts) {
  if (!existsSync(dir)) return [];
  const found = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "node_modules" || entry.name === "dist" || entry.name === "build") continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) found.push(...walkFiles(full, exts));
    else if (exts.some((ext) => entry.name.endsWith(ext))) found.push(full);
  }
  return found.sort();
}

function declaredTokens(css) {
  return [...new Set([...css.matchAll(/^\s*(--fuyu-plugin-[\w-]+)\s*:/gm)].map((match) => match[1]))].sort();
}

export function checkTokenContracts(root) {
  const problems = [];
  const expected = [...SLOT_THEME].sort();

  const tokensCssPath = join(root, "packages/plugin-base/src/client/tokens.css");
  const tokensCss = readFileSync(tokensCssPath, "utf8").replace(/\r\n/g, "\n");
  if (tokensCss !== pluginTokensCss()) {
    problems.push("packages/plugin-base/src/client/tokens.css is out of sync with packages/plugin-base/src/tokens.mjs");
  }

  const slotCssPath = join(root, "src/desktop/ui/features/plugin-kernel/PluginSlot.css");
  const slotCss = readFileSync(slotCssPath, "utf8");
  if (JSON.stringify(declaredTokens(slotCss)) !== JSON.stringify(expected)) {
    problems.push(`src/desktop/ui/features/plugin-kernel/PluginSlot.css tokens differ from SLOT_THEME (${expected.length})`);
  }
  if (!/\.plugin-slot\s*\{[^}]*color-scheme:\s*dark;/s.test(slotCss) || !/\.island-light\s+\.plugin-slot\s*\{[^}]*color-scheme:\s*light;/s.test(slotCss)) {
    problems.push("src/desktop/ui/features/plugin-kernel/PluginSlot.css must set color-scheme: dark on .plugin-slot and color-scheme: light on .island-light .plugin-slot");
  }

  const harnessPath = join(root, "packages/plugin-cli/src/shots/harness.mjs");
  const harness = readFileSync(harnessPath, "utf8");
  if (JSON.stringify(declaredTokens(harness)) !== JSON.stringify(expected)) {
    problems.push("packages/plugin-cli/src/shots/harness.mjs .plugin-slot tokens differ from SLOT_THEME");
  }

  return problems;
}

function checkPluginDirectory(root, dir, { label, manifest = null, hasClientUi = true, requireThemeToken = true } = {}) {
  const problems = [];
  const cssFiles = walkFiles(join(dir, "src"), [".css"]);
  const ownProperties = new Set();
  for (const full of cssFiles) {
    for (const [, name] of readFileSync(full, "utf8").matchAll(/(--[\w-]+)\s*:/g)) ownProperties.add(name);
  }
  let anyUsesThemeToken = false;
  for (const full of cssFiles) {
    const rel = relative(root, full).split(sep).join("/");
    const result = checkPluginCss(readFileSync(full, "utf8"), { file: rel, ownProperties });
    problems.push(...result.problems);
    if (result.usesThemeToken) anyUsesThemeToken = true;
  }
  if (requireThemeToken && cssFiles.length > 0 && !anyUsesThemeToken) {
    problems.push(`${label}: plugin stylesheets must consume --fuyu-plugin-* design tokens`);
  }

  const codeFiles = walkFiles(join(dir, "src"), [".ts", ".tsx", ".js", ".jsx", ".mjs"]).map((full) => ({
    file: relative(root, full).split(sep).join("/"),
    content: readFileSync(full, "utf8"),
  }));
  problems.push(...checkPluginLocaleSources(codeFiles, { label, hasClientUi, manifest }));
  return problems;
}

export function checkOfficialPluginHygiene(dir, { label, manifest = null } = {}) {
  const problems = [];
  for (const folder of ["build", "dist"]) {
    if (existsSync(join(dir, folder))) {
      problems.push(`${label}: source directory must not keep ${folder}/`);
    }
  }
  const gitignorePath = join(dir, ".gitignore");
  if (existsSync(gitignorePath) && /^\s*\/?build\/?\s*$/m.test(readFileSync(gitignorePath, "utf8"))) {
    problems.push(`${label}: .gitignore must not ignore build/ inside plugins/v3/official`);
  }
  const scripts = manifest?.scripts;
  if (scripts && typeof scripts === "object") {
    for (const key of ["build", "package"]) {
      if (typeof scripts[key] === "string" && !/--out\s+\S*node_modules\/\.cache\//.test(scripts[key])) {
        problems.push(`${label}: package.json scripts.${key} must direct --out into node_modules/.cache/`);
      }
    }
    if (typeof scripts.dev === "string" && !/dev-official\.mjs|--out\s+\S*node_modules\/\.cache\//.test(scripts.dev)) {
      problems.push(`${label}: package.json scripts.dev must use dev-official.mjs or --out into node_modules/.cache/`);
    }
  }
  return problems;
}

export function checkAllPlugins(root) {
  const problems = [];
  problems.push(...checkTokenContracts(root));

  const uiCssPath = join(root, "packages/plugin-base/src/client/ui.css");
  problems.push(...checkPluginCss(readFileSync(uiCssPath, "utf8"), {
    file: "packages/plugin-base/src/client/ui.css",
    allowMotion: true,
  }).problems);

  const templateDir = join(root, "packages/create-plugin/template");
  problems.push(...checkPluginDirectory(root, templateDir, {
    label: "packages/create-plugin/template",
    hasClientUi: true,
    requireThemeToken: true,
  }));

  const officialRoot = join(root, "plugins/v3/official");
  let checkedCount = 0;
  for (const entry of readdirSync(officialRoot, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    if (!entry.isDirectory()) continue;
    const dir = join(officialRoot, entry.name);
    const pkgPath = join(dir, "package.json");
    if (!existsSync(pkgPath)) continue;
    checkedCount += 1;
    const manifest = JSON.parse(readFileSync(pkgPath, "utf8"));
    const client = manifest?.fuyu?.client;
    const hasClientUi = Boolean(client && typeof client === "object" && Object.values(client).some((v) => typeof v === "string" && v.trim() !== ""));
    const label = manifest.name || `plugins/v3/official/${entry.name}`;
    problems.push(...checkOfficialPluginHygiene(dir, { label, manifest }));
    problems.push(...checkPluginDirectory(root, dir, {
      label,
      manifest,
      hasClientUi,
      requireThemeToken: hasClientUi,
    }));
  }

  return { problems, checkedCount };
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
  const { problems, checkedCount } = checkAllPlugins(root);
  for (const problem of problems) console.error(`[check:plugins] ${problem}`);
  if (problems.length === 0) {
    console.log(`[check:plugins] ${checkedCount} official plugin(s), template, and plugin-base tokens/UI passed.`);
  }
  return problems.length === 0 ? 0 : 1;
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  process.exitCode = main();
}
