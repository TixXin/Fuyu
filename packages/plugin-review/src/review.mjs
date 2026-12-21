import { companionChecks, companionSummary } from "./companions.mjs";
import { compareDryRuns } from "./dry-run-diff.mjs";
import { LOCKFILES, lineDelta } from "./files.mjs";
import { diffLockfiles } from "./lockfile.mjs";
import { slotAndCycleChecks } from "./slotChecks.mjs";
import { emptyVersion, scanVersion } from "./version.mjs";

export const FORMAT = "fuyu-plugin-review/1";
export const LINE_THRESHOLD = 300;
const TIER_ORDER = { red: 0, yellow: 1, info: 2 };
const COMPUTER_CONTROL_ALLOWED = new Set(["@fuyu/mobile-bridge"]);

const DEPRECATED_BUILTIN_ISLAND_SLOTS = Object.freeze([
  "island.alert/v1",
  "island.notice/v1",
  "island.line/v1",
  "island.side/v1",
]);

const SENSITIVE_LABELS = {
  "child-process": "运行程序（child_process）",
  vm: "vm 模块",
  eval: "eval 或把字符串当代码执行",
  "function-constructor": "new Function",
  "native-binding": "process.binding / dlopen",
  "import-nonliteral": "非字面量的动态 import()",
  "require-nonliteral": "非字面量的 require()",
  "home-dir": "用户主目录、临时目录或系统环境变量里的路径",
  "absolute-path": "绝对路径",
  "parent-path": "带 .. 的路径",
  "app-data": "浮屿或别的插件的数据目录",
  "dynamic-url": "运行时拼出来的网址",
  "ctx-rust": "插件代码直接访问内核专用 ctx.rust 桥接（市场与普通插件一律禁止）",
};
const OBFUSCATION_LABELS = {
  "obfuscator-names": "混淆器风格的变量名（_0x…）",
  "char-codes": "用 fromCharCode 拼字符串",
  "escape-density": "密集的 \\x / \\u 转义",
  "long-line": "超长行",
  "hex-block": "大块十六进制",
  "base64-block": "大块 base64",
  "high-entropy": "高熵长字符串",
};
const LAYOUT_REDLINE_LABELS = {
  "layout-secret-probe": "设置布局插件试图访问敏感输入框或宿主护栏节点",
  "layout-capture-snoop": "设置布局插件在捕获阶段全局监听键盘/输入/粘贴事件",
  "layout-dom-observer": "设置布局插件使用 MutationObserver 监控设置窗口 DOM",
  "layout-hide-guard": "设置布局插件试图用样式隐藏宿主布局切换或护栏提示",
};
const SURFACE_FINDING_LABELS = {
  "island-surface-tint-css": "岛面染色 setTint 试图传入自定义 CSS 类名、变量或样式",
  "island-surface-badge-builtin": "岛面角标 setBadge 试图标记内置岛页面（仅允许标记插件自有页面）",
  "island-surface-tint": "调用了岛面单色染色 setTint，会改变全岛底色，需核对用途",
};

function where(locations, limit = 5) {
  return locations.slice(0, limit).map(({ file, line }) => ({ file, line }));
}

function hostAllowed(host, network) {
  return network.some((pattern) => (pattern.startsWith("*.") ? host.endsWith(pattern.slice(1)) : host === pattern));
}

function setDiff(before, after) {
  const old = new Set(before);
  const now = new Set(after);
  return { added: [...now].filter((x) => !old.has(x)).sort(), removed: [...old].filter((x) => !now.has(x)).sort() };
}

function fileChecks(previous, next, add) {
  const trees = [["", previous.tree, next.tree]];
  if (next.built) trees.push(["built:", previous.built, next.built]);
  for (const [prefix, before, after] of trees) {
    for (const file of after.files.values()) {
      const path = `${prefix}${file.path}`;
      const old = before?.files.get(file.path);
      const changed = !old || old.hash !== file.hash;
      if (file.kind === "native") add("red", "files", "带 Node 原生扩展（.node）", { file: path });
      else if (file.kind === "executable") add("red", "files", "带可执行程序或编译过的代码", { file: path, detail: `${file.label}，${file.size} B` });
      else if (file.kind === "script" && changed) add("yellow", "files", old ? "脚本文件有改动" : "新的脚本文件", { file: path });
      else if (file.kind === "binary" && changed) add("yellow", "files", old ? "二进制文件有改动" : "新的二进制文件", { file: path, detail: `${file.size} B` });
    }
    for (const link of after.symlinks) add("yellow", "files", "符号链接", { file: `${prefix}${link}` });
  }
}

function lineStats(previous, next) {
  const paths = new Set([...previous.tree.files.keys(), ...next.tree.files.keys()]);
  let added = 0;
  let removed = 0;
  const changed = [];
  const created = [];
  const deleted = [];
  for (const path of [...paths].sort()) {
    const old = previous.tree.files.get(path);
    const now = next.tree.files.get(path);
    if (old && now && old.hash === now.hash) continue;
    if (!old) created.push(path);
    else if (!now) deleted.push(path);
    else changed.push(path);
    if (LOCKFILES.has(path.split("/").pop())) continue;
    const delta = lineDelta(old?.text ?? "", now?.text ?? "");
    added += delta.added;
    removed += delta.removed;
  }
  return { added, removed, files: { added: created, removed: deleted, changed } };
}

function dependencyChecks(previous, next, firstRelease, add) {
  const before = previous.facts.dependencies;
  const after = next.facts.dependencies;
  const declared = [];
  for (const key of new Set([...Object.keys(before), ...Object.keys(after)])) {
    if (before[key] === after[key]) continue;
    const [field, name] = [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
    declared.push({ field, name, from: before[key] ?? null, to: after[key] ?? null });
    add("yellow", "dependencies", before[key] === undefined ? "package.json 新增依赖" : after[key] === undefined ? "package.json 删除依赖" : "package.json 依赖范围变了", { file: "package.json", detail: `${field}: ${name} ${before[key] ?? "—"} → ${after[key] ?? "—"}` });
  }
  const lock = diffLockfiles(previous.lock.packages, next.lock.packages);
  const lockfile = next.lock.file ?? "lockfile";
  for (const item of lock.added) add("yellow", "dependencies", firstRelease ? "锁文件里的包" : "锁文件里新增的包", { file: lockfile, detail: `${item.name}@${item.versions.join(", ")}` });
  for (const item of lock.changed) add("yellow", "dependencies", "锁文件里换了版本的包", { file: lockfile, detail: `${item.name} ${item.from.join(", ")} → ${item.to.join(", ")}` });
  for (const item of lock.removed) add("yellow", "dependencies", "锁文件里删除的包", { file: lockfile, detail: `${item.name}@${item.versions.join(", ")}` });
  for (const item of lock.tampered) add("yellow", "dependencies", "同一版本的包，内容哈希或下载地址变了", { file: lockfile, detail: `${item.name}@${item.version}` });
  for (const item of lock.installScripts) add("yellow", "dependencies", "依赖带安装脚本", { file: lockfile, detail: `${item.name}@${item.version}` });
  if (next.lock.error) add("yellow", "dependencies", "锁文件读不懂", { file: lockfile, detail: next.lock.error });
  const hasRuntimeDeps = Object.keys(after).some((key) => !key.startsWith("peerDependencies:"));
  if (!next.lock.file && hasRuntimeDeps) add("yellow", "dependencies", "有依赖但没有锁文件（package-lock.json 或 pnpm-lock.yaml）", { file: "package.json" });
  const hooks = Object.keys(next.facts.installHooks).filter((hook) => previous.facts.installHooks[hook] !== next.facts.installHooks[hook]);
  for (const hook of hooks) add("yellow", "dependencies", "package.json 的安装脚本变了", { file: "package.json", detail: `scripts.${hook}` });
  return { declared, lockfile: next.lock.file, ...lock };
}

function sensitiveChecks(previous, next, add) {
  for (const [key, occurrences] of next.sensitive) {
    const kind = key.slice(0, key.indexOf("\u0000"));
    const isRedline = kind === "ctx-rust";
    const before = previous.sensitive.get(key)?.length ?? 0;
    if (!isRedline && occurrences.length <= before) continue;
    const first = occurrences[0];
    const detail = before ? `${before} → ${occurrences.length} 处` : occurrences.length > 1 ? `${occurrences.length} 处` : undefined;
    add(isRedline ? "red" : "yellow", "sensitive", SENSITIVE_LABELS[kind] ?? kind, { file: first.file, line: first.line, snippet: first.snippet, detail, kind, lines: occurrences.map((o) => o.line).slice(0, 10) });
  }
  const count = (list) => {
    const map = new Map();
    for (const item of list) map.set(`${item.kind}\u0000${item.file}`, (map.get(`${item.kind}\u0000${item.file}`) ?? 0) + 1);
    return map;
  };
  const before = count(previous.obfuscation);
  const seen = new Map();
  for (const item of next.obfuscation) {
    const key = `${item.kind}\u0000${item.file}`;
    seen.set(key, (seen.get(key) ?? 0) + 1);
    if (item.severity === "yellow" && seen.get(key) <= (before.get(key) ?? 0)) continue;
    add(item.severity, "obfuscation", OBFUSCATION_LABELS[item.kind] ?? item.kind, { file: item.file, line: item.line, snippet: item.snippet, detail: item.detail, kind: item.kind });
  }
}

const ASSET_THEME_EXT = [".json"];
const ASSET_PIXEL_FILE_EXT = [".json"];
const ASSET_PIXEL_SHEET_EXT = [".webp", ".png"];
const ASSET_VECTOR_EXT = [".svg"];
const ASSET_SOUND_EXT = [".wav", ".mp3", ".ogg", ".m4a"];
const ASSET_MAX_THEME_BYTES = 256 * 1024;
const ASSET_MAX_MASCOT_MANIFEST_BYTES = 64 * 1024;
const ASSET_MAX_MASCOT_SHEET_BYTES = 4 * 1024 * 1024;
const ASSET_MAX_MASCOT_VECTOR_BYTES = 256 * 1024;
const ASSET_MAX_SOUND_BYTES = 4 * 1024 * 1024;

function isSafeRelativePath(path) {
  if (typeof path !== "string" || path.trim() === "" || path.includes("\\") || path.includes("\0") || path.startsWith("/") || /^[A-Za-z]:/.test(path)) return false;
  return path.split("/").every((part) => part !== "" && part !== "." && part !== "..");
}

function isPureAssetPlugin(version) {
  const f = version.facts;
  if (version.manifestError || version.hasCodeFiles) return false;
  if (f.host || f.client.length > 0) return false;
  if (f.themes.length + f.mascots.length + f.soundPacks.length === 0) return false;
  if (f.permissions.length > 0 || f.network.length > 0 || f.experimental.length > 0) return false;
  if (f.provides.length > 0 || f.replaces.length > 0 || f.slots.length > 0 || f.slotPoints.length > 0 || f.extensionPoints.length > 0 || f.contributes.length > 0) return false;
  if (Object.keys(f.dependencies).length > 0 || Object.keys(f.installHooks).length > 0) return false;
  if (Object.keys(f.companions?.binaries ?? {}).length > 0 || f.companions?.python) return false;
  return true;
}

function assetChecks(next, add) {
  for (const svg of next.unsafeSvgs ?? []) {
    add("red", "sensitive", "SVG 资产包含脚本或内联事件处理器", { file: svg, kind: "svg-script" });
  }
  const tree = next.tree;
  const verifyFile = (relPath, field, extensions, maxBytes) => {
    if (!isSafeRelativePath(relPath)) {
      add("red", "manifest", "声明资产路径不合法", { file: "package.json", detail: `${field}: ${String(relPath)}` });
      return;
    }
    const lower = relPath.toLowerCase();
    if (!extensions.some((ext) => lower.endsWith(ext))) {
      add("red", "manifest", "声明资产扩展名不在白名单内", { file: "package.json", detail: `${field}: ${relPath}` });
      return;
    }
    const entry = tree.files.get(relPath);
    if (!entry) {
      add("red", "files", "声明资产文件缺失", { file: relPath, detail: field });
      return;
    }
    if (entry.size === 0 || entry.size > maxBytes) {
      add("red", "files", "声明资产文件为空或超过大小上限", { file: relPath, detail: `${entry.size} B (上限 ${maxBytes} B)` });
    }
  };
  for (const theme of next.facts.themes) {
    if (typeof theme.file === "string") verifyFile(theme.file, "fuyu.themes", ASSET_THEME_EXT, ASSET_MAX_THEME_BYTES);
  }
  for (const mascot of next.facts.mascots) {
    if (mascot.kind === "pixel") {
      if (typeof mascot.file === "string") verifyFile(mascot.file, "fuyu.mascots", ASSET_PIXEL_FILE_EXT, ASSET_MAX_MASCOT_MANIFEST_BYTES);
      if (typeof mascot.sheet === "string") verifyFile(mascot.sheet, "fuyu.mascots", ASSET_PIXEL_SHEET_EXT, ASSET_MAX_MASCOT_SHEET_BYTES);
    } else if (mascot.kind === "vector") {
      if (typeof mascot.file === "string") verifyFile(mascot.file, "fuyu.mascots", ASSET_VECTOR_EXT, ASSET_MAX_MASCOT_VECTOR_BYTES);
    }
  }
  for (const pack of next.facts.soundPacks) {
    if (!isSafeRelativePath(pack.dir) || !pack.events || typeof pack.events !== "object") continue;
    for (const [eventName, file] of Object.entries(pack.events)) {
      if (typeof file === "string") verifyFile(`${pack.dir}/${file}`, `fuyu.soundPacks.${eventName}`, ASSET_SOUND_EXT, ASSET_MAX_SOUND_BYTES);
    }
  }
}

export function compareVersions(previous, next, { oldDryRun = null, newDryRun = null, dependencyManifests = null } = {}) {
  const firstRelease = previous === null;
  const base = previous ?? emptyVersion();
  const findings = [];
  const add = (tier, check, message, extra = {}) => findings.push({ tier, check, message, ...Object.fromEntries(Object.entries(extra).filter(([, v]) => v !== undefined)) });
  const pureAsset = isPureAssetPlugin(next);
  if (firstRelease) {
    if (pureAsset) add("info", "release", "纯静态资产插件（无 JS 代码），自动判定为绿档");
    else add("yellow", "release", "首次上架，没有可比的旧版本：维护者要通读源码");
  }
  if (next.manifestError) add("red", "manifest", "读不到 package.json", { file: "package.json", detail: next.manifestError });
  assetChecks(next, add);
  slotAndCycleChecks(next, add, dependencyManifests);

  const facts = next.facts;
  if (facts.experimental.length) add("red", "manifest", "用了实验接口（fuyu.experimental 不为空），市场不收", { file: "package.json", detail: facts.experimental.join(", ") });
  for (const slot of facts.slots) {
    if (DEPRECATED_BUILTIN_ISLAND_SLOTS.includes(slot)) {
      add("red", "manifest", `声明了已弃用的内置岛面插槽（${slot}），第三方请改用公开服务 island.surface/v1`, {
        file: "package.json",
        detail: slot,
      });
    }
  }
  const usesSettingsLayout = facts.slots.includes("settings.layout/v1") || next.referencesSettingsLayout;
  if (usesSettingsLayout) {
    add("yellow", "manifest", "声明了设置窗口布局插槽（settings.layout/v1），将包裹全部设置页容器，需重点人工复核", { file: "package.json", detail: "settings.layout/v1" });
    for (const item of next.layoutRedlines) {
      add("red", "sensitive", LAYOUT_REDLINE_LABELS[item.kind] ?? item.kind, {
        file: item.file,
        line: item.line,
        snippet: item.snippet,
        detail: item.detail,
        kind: item.kind,
      });
    }
  }
  for (const field of ["provides", "replaces", "extensionPoints", "contributes", "slotPoints"]) {
    const diff = setDiff(base.facts[field], facts[field]);
    for (const item of diff.added) add("yellow", "manifest", `fuyu.${field} 新增`, { file: "package.json", detail: item });
    for (const item of diff.removed) add("yellow", "manifest", `fuyu.${field} 删除`, { file: "package.json", detail: item });
  }
  if (facts.permissions.includes("approvals:read")) {
    add("yellow", "manifest", "声明了 Agent 审批读取权限（approvals:read），可查看待审命令与审批事件", { file: "package.json", detail: "approvals:read" });
  }
  if (facts.permissions.includes("approvals:decide")) {
    add("yellow", "sensitive", "声明了 Agent 审批裁决权限（approvals:decide），可代用户允许或拒绝 Agent 命令", { file: "package.json", detail: "approvals:decide", kind: "approvals-decide" });
  }
  if (facts.permissions.includes("approvals:submit")) {
    add("yellow", "sensitive", "声明了 Agent 审批提交权限（approvals:submit），可以替没有审批钩子的代理在岛上弹审批卡片，并据结果放行或拦截它的命令", { file: "package.json", detail: "approvals:submit", kind: "approvals-submit" });
  }
  if (facts.permissions.includes("system:read")) {
    add("yellow", "manifest", "声明了系统状态读取权限（system:read），可读取音量、亮度、音频设备、硬件与防休眠状态", { file: "package.json", detail: "system:read" });
  }
  if (facts.permissions.includes("computer:read")) {
    add("yellow", "sensitive", "声明了桌面读取权限（computer:read），可列出窗口、读取其他应用的界面结构并截取窗口画面", { file: "package.json", detail: "computer:read", kind: "computer-read" });
  }
  if (facts.permissions.includes("computer:control")) {
    if (COMPUTER_CONTROL_ALLOWED.has(facts.name)) {
      add("yellow", "sensitive", "声明了桌面操控权限（computer:control）：官方手机远控插件用它在手机上点选操控电脑，用户要在电脑设置「手机远控」里打开「能控制电脑」才生效（用户 12-11 定的放行，别的插件仍标红）", { file: "package.json", detail: "computer:control", kind: "computer-control" });
    } else {
      add("red", "sensitive", "声明了桌面操控权限（computer:control），用户在设置里打开后可以点击、输入和改写其他应用里的控件", { file: "package.json", detail: "computer:control", kind: "computer-control" });
    }
  }
  const systemWriteReviews = [
    ["system:audio", "声明了系统音频控制权限（system:audio），可调节音量、静音或切换默认音频输出设备", "system-audio"],
    ["system:display", "声明了系统显示控制权限（system:display），可调节屏幕亮度", "system-display"],
    ["system:power", "声明了系统电源控制权限（system:power），可开关防休眠锁，并能锁屏、睡眠或关掉屏幕", "system-power"],
    ["system:apps", "声明了系统应用控制权限（system:apps），可启动应用或触发内存整理", "system-apps"],
    ["system:radio", "声明了蓝牙和 Wi-Fi 开关权限（system:radio），用户打开后可开关电脑的蓝牙和 Wi-Fi", "system-radio"],
    ["input:simulate", "声明了模拟键盘输入权限（input:simulate），用户打开后可往最前面的应用里打字和按键；插件说明里要写明为什么需要它", "input-simulate"],
    ["mcp:client", "声明了调用 MCP 服务器权限（mcp:client），用户在插件详情里逐个打开后，可调用户在设置里配好的 MCP 服务器的工具；插件说明里要写明会调哪些工具、做什么", "mcp-client"],
    ["windows:read", "声明了窗口读取权限（windows:read），用户打开后可列出其他应用窗口的标题、位置和所在显示器", "windows-read"],
    ["windows:write", "声明了窗口管理权限（windows:write），用户打开后可移动、缩放、最小化和分屏其他应用的窗口", "windows-write"],
    ["windows:above-fullscreen", "声明了全屏上浮窗口权限（windows:above-fullscreen），窗口可覆盖在全屏应用之上显示，需核实合理性", "windows-above-fullscreen"],
    ["clipboard:rich", "声明了富剪贴板历史读取权限（clipboard:rich），可读取剪贴板文件列表、HTML 片段与来源应用元数据，需核实合理性", "clipboard-rich"],
    ["capture:screen", "声明了屏幕捕获权限（capture:screen），用户打开后可读取显示器与窗口几何并抓取屏幕像素；插件说明里要写明为什么需要它", "capture-screen"],
    ["ocr:read", "声明了本地 OCR 与二维码识别权限（ocr:read），可对传入图片或本地图片路径运行文字与二维码识别", "ocr-read"],
    ["drag:files", "声明了原生文件拖出权限（drag:files），用户打开后可从当前窗口向系统其他应用发起文件拖拽；插件说明里要写明为什么需要它", "drag-files"],
    ["biometrics:authenticate", "声明了系统生物识别验证权限（biometrics:authenticate），用户打开后可唤起 Touch ID / 系统密码验证框；插件说明里要写明为什么需要它", "biometrics-authenticate"],
    ["desktop:layout", "声明了全局桌面组件布局权限（desktop:layout），可查看、修改和删除其他插件及内置的桌面组件实例；仅操作本插件实例不需要该权限，插件说明里要写明为什么需要它", "desktop-layout"],
    ["desktop:bounds", "声明了桌面几何边界读取权限（desktop:bounds），可读取显示器尺寸、工作区可用边界与缩放比例", "desktop-bounds"],
    ["desktop:media", "声明了桌面媒体授权权限（desktop:media），可唤起系统文件或文件夹选择器读取用户选定的图片资产供桌面画布使用；插件说明里要写明为什么需要它", "desktop-media"],
    ["settings:desktop-widgets", "声明了桌面组件设置存储权限（settings:desktop-widgets），可通过 settings.kv/v1 读写 fuyu-desktop-widgets 布局与配置，需重点核实是否为桌面画布基座插件", "settings-desktop-widgets"],
    ["pointer:region", "声明了指针区域监听权限（pointer:region），可在鼠标进出指定屏幕矩形区域时收到事件；插件说明里要写明为什么需要它", "pointer-region"],
    ["pointer:global", "声明了全局指针监听权限（pointer:global），用户在设置里打开后可按限频接收全局鼠标位置移动事件；插件说明里要写明为什么需要它", "pointer-global"],
    ["selection:read", "声明了选中文字读取权限（selection:read），用户在设置里打开后可在命令触发时读取前台应用选中的文字；插件说明里要写明为什么需要它", "selection-read"],
    ["notifications:show", "声明了系统通知发送权限（notifications:show），可向操作系统通知中心发送横幅通知", "notifications-show"],
    ["agents:transcript", "声明了读取 AI 会话内容权限（agents:transcript），用户打开后可读本机 AI 编程助手的完整对话（提问、回复、命令和输出）；插件说明里要写明为什么需要它", "agents-transcript"],
    ["island:surface-elevated", "声明了岛面高优先显示权限（island:surface-elevated），用户打开后可使用 50–79 高优先车道、下垂提示与常显状态行；插件说明里要写明为什么需要它", "island-surface-elevated"],
    ["island:surface-force-reveal", "声明了岛面强制探出权限（island:surface-force-reveal），用户打开后可绕过收起静默设置主动探出（仍受勿扰和 10 分钟 3 次额度限制）；插件说明里要写明为什么需要它", "island-surface-force-reveal"],
    ["island:surface-urgent-page", "声明了岛面紧急弹起页面权限（island:surface-urgent-page），用户打开后可在收到紧急事件时主动弹起本插件的岛页面（仍受勿扰和 10 分钟 3 次额度限制）；插件说明里要写明为什么需要它", "island-surface-urgent-page"],
    ["island:surface-status", "声明了全岛状态灯权限（island:surface-status），用户打开后可参与全岛单一状态灯仲裁；插件说明里要写明为什么需要它", "island-surface-status"],
  ];
  for (const [scope, message, kind] of systemWriteReviews) {
    if (facts.permissions.includes(scope)) {
      add("yellow", "sensitive", message, { file: "package.json", detail: scope, kind });
    }
  }
  const networkDiff = setDiff(base.facts.network, facts.network);
  for (const host of networkDiff.added) add("yellow", "network", "fuyu.network 新声明的域名", { file: "package.json", detail: host });
  companionChecks(base, next, add);

  const modules = setDiff(base.modules.keys(), next.modules.keys());
  for (const name of modules.added) {
    const locations = next.modules.get(name);
    add("yellow", "nodeApis", "新用到的 Node 内置模块", { detail: name, file: locations[0].file, line: locations[0].line, locations: where(locations) });
  }
  if (facts.nodeApis) {
    const undeclared = [...next.modules.keys()].filter((name) => !facts.nodeApis.includes(name)).sort();
    if (undeclared.length) add("yellow", "nodeApis", "代码用到的 Node 模块不在清单的 fuyu.nodeApis 里", { file: "package.json", detail: undeclared.join(", ") });
  }

  const undeclaredDomains = [];
  for (const [host, locations] of [...next.domains].sort(([a], [b]) => a.localeCompare(b))) {
    const isNew = !base.domains.has(host);
    const declared = hostAllowed(host, facts.network);
    if (!declared) undeclaredDomains.push(host);
    if (!isNew && declared) continue;
    const hidden = locations.some((l) => l.concatenated);
    const parts = [isNew ? "新出现的域名" : "域名", declared ? null : "没在 fuyu.network 里声明", hidden ? "由字符串拼接得到" : null].filter(Boolean);
    add("yellow", "network", parts.join("，"), { detail: host, file: locations[0].file, line: locations[0].line, locations: where(locations) });
  }

  const dependencies = dependencyChecks(base, next, firstRelease, add);
  sensitiveChecks(base, next, add);
  const surfaceBefore = new Map();
  for (const item of base.surfaceFindings ?? []) {
    const key = `${item.kind}\u0000${item.file}`;
    surfaceBefore.set(key, (surfaceBefore.get(key) ?? 0) + 1);
  }
  const surfaceSeen = new Map();
  for (const item of next.surfaceFindings ?? []) {
    const key = `${item.kind}\u0000${item.file}`;
    surfaceSeen.set(key, (surfaceSeen.get(key) ?? 0) + 1);
    if (item.tier === "yellow" && surfaceSeen.get(key) <= (surfaceBefore.get(key) ?? 0)) continue;
    add(item.tier, "sensitive", SURFACE_FINDING_LABELS[item.kind] ?? item.kind, { file: item.file, line: item.line, snippet: item.snippet, kind: item.kind });
  }
  fileChecks(base, next, add);
  const dryRun = compareDryRuns(firstRelease ? null : oldDryRun, newDryRun, add);
  const lines = lineStats(base, next);
  if (!firstRelease && lines.added + lines.removed > LINE_THRESHOLD) {
    add("yellow", "size", `源码改动超过 ${LINE_THRESHOLD} 行`, { detail: `+${lines.added} / -${lines.removed}` });
  }

  findings.sort((a, b) => TIER_ORDER[a.tier] - TIER_ORDER[b.tier]);
  const tier = findings.some((f) => f.tier === "red") ? "red" : findings.some((f) => f.tier === "yellow") ? "yellow" : "green";
  return {
    format: FORMAT,
    tier,
    plugin: { name: facts.name ?? base.facts.name, from: firstRelease ? null : base.facts.version, to: facts.version },
    firstRelease,
    findings,
    summary: {
      nodeApis: { all: [...next.modules.keys()].sort(), added: modules.added, removed: modules.removed, declared: facts.nodeApis },
      network: { declared: facts.network, used: [...next.domains.keys()].sort(), added: setDiff(base.domains.keys(), next.domains.keys()).added, undeclared: undeclaredDomains },
      dependencies,
      manifest: { provides: facts.provides, replaces: facts.replaces, slotPoints: facts.slotPoints, extensionPoints: facts.extensionPoints, contributes: facts.contributes, permissions: facts.permissions, experimental: facts.experimental },
      files: lines.files,
      lines: { added: lines.added, removed: lines.removed, threshold: LINE_THRESHOLD },
      binaries: [...next.tree.files.values()].filter((f) => f.kind !== "text").map((f) => ({ file: f.path, kind: f.kind, ...(f.label ? { label: f.label } : {}), size: f.size })),
      companions: companionSummary(facts),
      built: Boolean(next.built),
      dryRun,
    },
  };
}

export function review({ oldDir = null, newDir, oldBuilt = null, newBuilt = null, oldDryRun = null, newDryRun = null, dependencyManifests = null }) {
  if (!newDir) throw new TypeError("newDir is required");
  const previous = oldDir ? scanVersion(oldDir, oldBuilt) : null;
  return compareVersions(previous, scanVersion(newDir, newBuilt), { oldDryRun, newDryRun, dependencyManifests });
}
