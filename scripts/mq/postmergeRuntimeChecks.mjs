import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { pluginTokensCss, SLOT_THEME, SLOT_THEME_SET } from "../../packages/plugin-base/src/tokens.mjs";
import { checkPluginCss, checkPluginLocaleSources } from "../check/check-plugins.mjs";
import { tryGit } from "./settings.mjs";

const CONTRACT_FILES = new Set([
  "packages/plugin-base/src/tokens.mjs",
  "packages/plugin-base/src/client/tokens.css",
  "packages/plugin-base/src/client/ui.css",
  "src/desktop/ui/features/plugin-kernel/PluginSlot.css",
  "packages/plugin-cli/src/shots/harness.mjs",
]);
const SETTINGS_SOURCES = [
  { key: "fuyu-settings", file: "src/desktop/ui/lib/settings/settingsDefaults.ts", expr: "m.DEFAULT_SETTINGS" },
  { key: "fuyu-translation-settings", file: "src/desktop/ui/lib/ai-services/storage.ts", expr: "m.DEFAULT_SETTINGS" },
  { key: "fuyu-screenshot-settings", file: "src/desktop/ui/features/screenshot/settings.ts", expr: "m.normalizeScreenshotSettings(undefined)" },
  { key: "fuyu-agent-sounds", file: "src/desktop/ui/features/agent-status/sounds/storage.ts", expr: "m.DEFAULT_AGENT_SOUND_SETTINGS" },
  { key: "fuyu-agent-approval", file: "src/desktop/ui/features/agent-status/approvals/storage.ts", expr: "m.DEFAULT_AGENT_APPROVAL_SETTINGS" },
  { key: "fuyu-agent-push", file: "src/desktop/ui/features/agent-status/push/storage.ts", expr: "m.DEFAULT_AGENT_PUSH_SETTINGS" },
  { key: "fuyu-voice-input", file: "src/desktop/ui/features/voice-input/settings.ts", expr: "m.DEFAULT_VOICE_INPUT_SETTINGS" },
];
const BACKUP_FILE = "src/desktop/ui/lib/settings-backup/backup.ts";
const WHITELIST_FILE = "src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json";
const SETTINGS_TRIGGER_FILES = new Set([WHITELIST_FILE, BACKUP_FILE, ...SETTINGS_SOURCES.map((s) => s.file)]);
const VALID_SYNC_MODES = new Set(["sync", "local", "firstMergeOnly", "byId", "optional"]);

function makeTempWorkspace(cwd) {
  const dir = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-postmerge-")));
  writeFileSync(path.join(dir, "package.json"), `${JSON.stringify({ type: "module", private: true })}\n`, "utf8");
  const modules = path.join(cwd, "node_modules");
  if (existsSync(modules)) symlinkSync(modules, path.join(dir, "node_modules"), "junction");
  return dir;
}

function removeTempWorkspace(dir) {
  const link = path.join(dir, "node_modules");
  if (existsSync(link)) unlinkSync(link);
  rmSync(dir, { recursive: true, force: true });
}

function evalNode(cwd, script) {
  const res = spawnSync(process.execPath, ["--input-type=module", "-e", script], { cwd, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (res.status !== 0) return { error: (res.stderr || res.stdout || "执行失败").trim() };
  return { data: JSON.parse(res.stdout.trim()) };
}

function evalWithTempFiles(cwd, head, readBlob, files, buildScript) {
  const dir = makeTempWorkspace(cwd);
  try {
    for (const file of files) {
      const content = readBlob(cwd, head, file);
      if (content === null) continue;
      const target = path.join(dir, file);
      mkdirSync(path.dirname(target), { recursive: true });
      writeFileSync(target, content, "utf8");
    }
    return evalNode(dir, buildScript(dir));
  } catch (error) {
    return { error: error.message };
  } finally {
    removeTempWorkspace(dir);
  }
}

function withRootFor(cwd, rev, paths, run) {
  const dirty = tryGit(["status", "--porcelain", "--", ...paths], cwd).out.trim();
  const sameAsHead = rev === "HEAD" || tryGit(["diff", "--quiet", "HEAD", rev, "--", ...paths], cwd).ok;
  if (!dirty && sameAsHead) return run(cwd);
  const dir = makeTempWorkspace(cwd);
  try {
    const env = { ...process.env, GIT_INDEX_FILE: path.join(dir, ".git-index") };
    execFileSync("git", ["read-tree", rev], { cwd, env });
    const listed = execFileSync("git", ["ls-tree", "-r", "-z", "--name-only", rev, "--", ...paths], { cwd, maxBuffer: 64 * 1024 * 1024 });
    if (listed.length) {
      const prefix = `${dir.replace(/\\/g, "/")}/`;
      execFileSync("git", ["checkout-index", "--force", "-z", "--stdin", `--prefix=${prefix}`], { cwd, env, input: listed });
    }
    return run(dir);
  } finally {
    removeTempWorkspace(dir);
  }
}

function declaredTokens(css) {
  return [...new Set([...css.matchAll(/^\s*(--fuyu-plugin-[\w-]+)\s*:/gm)].map((m) => m[1]))].sort();
}

function problemFile(problem, fallback) {
  const match = problem.match(/^([^\s:]+)(?::\d+)?(?::|\s{2})/);
  return match && match[1].includes("/") ? match[1] : fallback;
}

export function checkPlugins(ctx) {
  const touchedDirs = new Set();
  let contractTouched = false;
  for (const file of [...ctx.changed, ...ctx.deleted]) {
    if (CONTRACT_FILES.has(file)) contractTouched = true;
    if (file.startsWith("packages/create-plugin/template/")) touchedDirs.add("packages/create-plugin/template");
    const m = file.match(/^(plugins\/v3\/official\/[^/]+)\//);
    if (m) touchedDirs.add(m[1]);
  }
  if (!touchedDirs.size && !contractTouched) return false;
  let allowedTokens = SLOT_THEME_SET;
  let expectedTokens = [...SLOT_THEME].sort();
  let expectedCss = pluginTokensCss();
  if (ctx.changed.includes("packages/plugin-base/src/tokens.mjs")) {
    const loaded = evalWithTempFiles(ctx.cwd, ctx.head, ctx.readBlob, ["packages/plugin-base/src/tokens.mjs"], (dir) => {
      const url = pathToFileURL(path.join(dir, "packages/plugin-base/src/tokens.mjs")).href;
      return `import { SLOT_THEME, pluginTokensCss } from ${JSON.stringify(url)}; console.log(JSON.stringify({ tokens: [...SLOT_THEME].sort(), css: pluginTokensCss() }));`;
    });
    if (loaded.error) {
      ctx.fail("plugins", "packages/plugin-base/src/tokens.mjs", `加载 tokens.mjs 失败：${loaded.error}`);
      return true;
    }
    expectedTokens = loaded.data.tokens;
    allowedTokens = new Set(expectedTokens);
    expectedCss = loaded.data.css;
  }
  if (contractTouched) {
    const tokensCss = ctx.readBlob(ctx.cwd, ctx.head, "packages/plugin-base/src/client/tokens.css");
    if (tokensCss !== null && tokensCss.replace(/\r\n/g, "\n") !== expectedCss) {
      ctx.fail("plugins", "packages/plugin-base/src/client/tokens.css", "tokens.css 与 packages/plugin-base/src/tokens.mjs 不同步");
    }
    const slotCss = ctx.readBlob(ctx.cwd, ctx.head, "src/desktop/ui/features/plugin-kernel/PluginSlot.css");
    if (slotCss !== null) {
      if (JSON.stringify(declaredTokens(slotCss)) !== JSON.stringify(expectedTokens)) {
        ctx.fail("plugins", "src/desktop/ui/features/plugin-kernel/PluginSlot.css", `PluginSlot.css token 列表与 SLOT_THEME（${expectedTokens.length}）不一致`);
      }
      if (!/\.plugin-slot\s*\{[^}]*color-scheme:\s*dark;/s.test(slotCss) || !/\.island-light\s+\.plugin-slot\s*\{[^}]*color-scheme:\s*light;/s.test(slotCss)) {
        ctx.fail("plugins", "src/desktop/ui/features/plugin-kernel/PluginSlot.css", "PluginSlot.css 必须设置 .plugin-slot dark 与 .island-light .plugin-slot light");
      }
    }
    const harness = ctx.readBlob(ctx.cwd, ctx.head, "packages/plugin-cli/src/shots/harness.mjs");
    if (harness !== null && JSON.stringify(declaredTokens(harness)) !== JSON.stringify(expectedTokens)) {
      ctx.fail("plugins", "packages/plugin-cli/src/shots/harness.mjs", "harness.mjs .plugin-slot token 与 SLOT_THEME 不一致");
    }
    const uiCss = ctx.readBlob(ctx.cwd, ctx.head, "packages/plugin-base/src/client/ui.css");
    if (uiCss !== null) {
      for (const p of checkPluginCss(uiCss, { file: "packages/plugin-base/src/client/ui.css", allowedTokens, allowMotion: true }).problems) {
        ctx.fail("plugins", "packages/plugin-base/src/client/ui.css", p);
      }
    }
  }
  for (const dir of [...touchedDirs].sort()) {
    const isTemplate = dir === "packages/create-plugin/template";
    const pkgRaw = isTemplate ? null : ctx.readBlob(ctx.cwd, ctx.head, `${dir}/package.json`);
    if (!isTemplate && pkgRaw === null) continue;
    const manifest = pkgRaw ? JSON.parse(pkgRaw) : null;
    const client = manifest?.fuyu?.client;
    const hasClientUi = isTemplate || Boolean(client && typeof client === "object" && Object.values(client).some((v) => typeof v === "string" && v.trim() !== ""));
    const label = manifest?.name || dir;
    const prefix = `${dir}/src/`;
    const skip = (f) => /(?:^|\/)(node_modules|dist|build)\//.test(f);
    const cssFiles = [...ctx.tree.files].filter((f) => f.startsWith(prefix) && !skip(f) && f.endsWith(".css")).sort();
    const codeExts = [".ts", ".tsx", ".js", ".jsx", ".mjs"];
    const codeFilePaths = [...ctx.tree.files]
      .filter((f) => f.startsWith(prefix) && !skip(f) && codeExts.some((ext) => f.endsWith(ext)))
      .sort();
    const batch = ctx.readBlobs(ctx.cwd, ctx.head, [...cssFiles, ...codeFilePaths]);
    const ownProperties = new Set();
    const cssSources = cssFiles.map((file) => {
      const content = batch.get(file) ?? "";
      for (const [, name] of content.matchAll(/(--[\w-]+)\s*:/g)) ownProperties.add(name);
      return { file, content };
    });
    let anyThemeToken = false;
    for (const { file, content } of cssSources) {
      const res = checkPluginCss(content, { file, allowedTokens, ownProperties });
      for (const p of res.problems) ctx.fail("plugins", problemFile(p, file), p);
      if (res.usesThemeToken) anyThemeToken = true;
    }
    if (hasClientUi && cssFiles.length > 0 && !anyThemeToken) {
      ctx.fail("plugins", cssFiles[0], `${label}: 插件样式必须使用 --fuyu-plugin-* 设计 token`);
    }
    const codeFiles = codeFilePaths.map((file) => ({ file, content: batch.get(file) ?? "" }));
    const fallbackFile = ctx.changed.find((f) => f.startsWith(`${dir}/`)) ?? `${dir}/package.json`;
    for (const p of checkPluginLocaleSources(codeFiles, { label, hasClientUi, manifest })) {
      ctx.fail("plugins", problemFile(p, fallbackFile), p);
    }
  }
  return true;
}

export function checkI18n(ctx) {
  const i18nChanged = [...ctx.changed, ...ctx.deleted].filter((f) => f.startsWith("src/desktop/ui/i18n/"));
  if (!i18nChanged.length || !ctx.tree.files.has("src/desktop/ui/i18n/index.ts")) return false;
  const result = withRootFor(ctx.cwd, ctx.head, ["src"], (root) => {
    const url = pathToFileURL(path.join(root, "src/desktop/ui/i18n/index.ts")).href;
    const script = [
      `import { TRANSLATIONS } from ${JSON.stringify(url)};`,
      `const flat = (v, p = "") => Object.entries(v).flatMap(([k, x]) => x && typeof x === "object" ? flat(x, p + k + ".") : [[p + k, x]]);`,
      `const zh = new Map(flat(TRANSLATIONS["zh-CN"]));`,
      `const en = new Map(flat(TRANSLATIONS.en));`,
      `const issues = [];`,
      `for (const [k, v] of zh) { if (!en.has(k)) issues.push({ key: k, msg: "缺失 en 翻译键：" + k }); if (typeof v !== "function" && !(typeof v === "string" && v.trim())) issues.push({ key: k, msg: "zh-CN 翻译为空：" + k }); }`,
      `for (const [k, v] of en) { if (!zh.has(k)) issues.push({ key: k, msg: "缺失 zh-CN 翻译键：" + k }); if (typeof v !== "function" && !(typeof v === "string" && v.trim())) issues.push({ key: k, msg: "en 翻译为空：" + k }); }`,
      `console.log(JSON.stringify(issues));`,
    ].join("\n");
    return evalNode(root, script);
  });
  if (result.error) {
    ctx.fail("i18n", i18nChanged[0] ?? "src/desktop/ui/i18n/index.ts", `检查 i18n 失败：${result.error}`);
    return true;
  }
  for (const { key, msg } of result.data) {
    const [section, sub] = key.split(".");
    const guessed = [
      `src/desktop/ui/i18n/sections/${section}/${sub}.ts`,
      `src/desktop/ui/i18n/sections/${section}.ts`,
      ...i18nChanged,
      "src/desktop/ui/i18n/index.ts",
    ].find((f) => ctx.changed.includes(f) || ctx.tree.files.has(f));
    ctx.fail("i18n", guessed ?? "src/desktop/ui/i18n/index.ts", msg);
  }
  return true;
}

export function checkSettingsWhitelist(ctx) {
  const touched = [...ctx.changed, ...ctx.deleted].filter((f) => SETTINGS_TRIGGER_FILES.has(f));
  if (!touched.length || !ctx.tree.files.has(WHITELIST_FILE)) return false;
  let whitelist;
  try {
    whitelist = JSON.parse(ctx.readBlob(ctx.cwd, ctx.head, WHITELIST_FILE));
  } catch (error) {
    ctx.fail("settings-whitelist", WHITELIST_FILE, `JSON 解析失败：${error.message}`);
    return true;
  }
  const activeSources = SETTINGS_SOURCES.filter((s) => ctx.tree.files.has(s.file));
  const hasBackup = ctx.tree.files.has(BACKUP_FILE);
  const loaded = withRootFor(ctx.cwd, ctx.head, ["src"], (root) => {
    const lines = ["const out = { backupKeys: null, objects: {} };"];
    if (hasBackup) {
      lines.push(`const b = await import(${JSON.stringify(pathToFileURL(path.join(root, BACKUP_FILE)).href)}); out.backupKeys = b.BACKUP_KEYS;`);
    }
    for (const s of activeSources) {
      lines.push(`{ const m = await import(${JSON.stringify(pathToFileURL(path.join(root, s.file)).href)}); out.objects[${JSON.stringify(s.key)}] = Object.keys(${s.expr}); }`);
    }
    lines.push("console.log(JSON.stringify(out));");
    return evalNode(root, lines.join("\n"));
  });
  if (loaded.error) {
    ctx.fail("settings-whitelist", touched[0], `加载设置定义失败：${loaded.error}`);
    return true;
  }
  const wlKeys = whitelist.keys ?? {};
  if (Array.isArray(loaded.data.backupKeys)) {
    const backupSet = new Set(loaded.data.backupKeys);
    for (const key of loaded.data.backupKeys) {
      if (!(key in wlKeys)) {
        ctx.fail("settings-whitelist", ctx.changed.includes(BACKUP_FILE) ? BACKUP_FILE : WHITELIST_FILE, `新设置键 ${key} 未登记到 ${WHITELIST_FILE}`);
      }
    }
    for (const key of Object.keys(wlKeys)) {
      if (!backupSet.has(key)) ctx.fail("settings-whitelist", WHITELIST_FILE, `${WHITELIST_FILE} 中的 ${key} 不在 BACKUP_KEYS 中`);
    }
  }
  for (const s of activeSources) {
    const fields = loaded.data.objects[s.key] ?? [];
    const rule = wlKeys[s.key];
    const blame = ctx.changed.includes(s.file) ? s.file : WHITELIST_FILE;
    if (!rule || typeof rule !== "object" || !rule.fields) {
      ctx.fail("settings-whitelist", blame, `${s.key} 在 ${WHITELIST_FILE} 中缺少 fields 映射`);
      continue;
    }
    const defaultSet = new Set(fields);
    for (const field of fields) {
      if (!(field in rule.fields)) ctx.fail("settings-whitelist", blame, `${s.key}.${field} 未登记到 ${WHITELIST_FILE}`);
    }
    for (const field of Object.keys(rule.fields)) {
      if (!defaultSet.has(field)) ctx.fail("settings-whitelist", WHITELIST_FILE, `${WHITELIST_FILE} 中 ${s.key}.${field} 在默认设置里不存在`);
    }
  }
  for (const [key, rule] of Object.entries(wlKeys)) {
    const modes = typeof rule === "string" ? [rule] : Object.values(rule?.fields ?? {});
    for (const mode of modes) {
      if (!VALID_SYNC_MODES.has(mode)) ctx.fail("settings-whitelist", WHITELIST_FILE, `${key} 使用了未知同步模式：${mode}`);
    }
  }
  const memberSet = new Set(Object.values(whitelist.optionalGroups ?? {}).flat());
  for (const [key, rule] of Object.entries(wlKeys)) {
    const optionalItems = typeof rule === "string"
      ? (rule === "optional" ? [key] : [])
      : Object.entries(rule?.fields ?? {}).filter(([, m]) => m === "optional").map(([f]) => `${key}/${f}`);
    for (const item of optionalItems) {
      if (!memberSet.has(item)) ctx.fail("settings-whitelist", WHITELIST_FILE, `optional 设置项 ${item} 未归入 optionalGroups`);
    }
  }
  return true;
}
