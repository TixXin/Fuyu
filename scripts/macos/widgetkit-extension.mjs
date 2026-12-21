import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const WIDGET_BUNDLE_ID = "com.tixxin.fuyu.widgets";
export const WIDGET_GROUP_SUFFIX = "com.tixxin.fuyu.widgets";
export const WIDGET_APPEX_NAME = "FuyuWidgets.appex";
export const WIDGET_APPEX_RELATIVE_PATH = `Contents/PlugIns/${WIDGET_APPEX_NAME}`;
const TEAM_ID_RE = /^[A-Z0-9]{10}$/;

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
export const projectDir = path.join(root, "src", "desktop", "tauri", "macos", "FuyuWidgets");
export const projectFile = path.join(projectDir, "FuyuWidgets.xcodeproj");
export const mainEntitlementsFile = path.join(root, "src", "desktop", "tauri", "Entitlements.plist");
export const outputDir = path.join(root, "src", "desktop", "tauri", "target", "fuyu-widgets");
export const builtAppexPath = path.join(outputDir, WIDGET_APPEX_NAME);

export function resolveWidgetAppGroup({ teamId = process.env.APPLE_TEAM_ID ?? "" } = {}) {
  const trimmed = typeof teamId === "string" ? teamId.trim() : "";
  if (!trimmed || trimmed === "TEAM_ID" || trimmed === "<TEAM_ID>") return null;
  if (!TEAM_ID_RE.test(trimmed)) {
    throw new Error(`invalid Apple Team ID "${trimmed}"; expected 10 uppercase letters or digits`);
  }
  return `${trimmed}.${WIDGET_GROUP_SUFFIX}`;
}

export function renderWidgetExtensionEntitlements({ teamId = null } = {}) {
  const group = resolveWidgetAppGroup({ teamId });
  const groupLines = group
    ? [
        "  <key>com.apple.security.application-groups</key>",
        "  <array>",
        `    <string>${group}</string>`,
        "  </array>",
      ]
    : [];
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">',
    "<dict>",
    "  <key>com.apple.security.app-sandbox</key>",
    "  <true/>",
    ...groupLines,
    "</dict>",
    "</plist>",
    "",
  ].join("\n");
}

export function renderMainAppEntitlements(basePlist, { teamId = null } = {}) {
  const stripped = basePlist
    .replace(/\s*<key>com\.apple\.security\.app-sandbox<\/key>\s*<(?:true|false)\/>/g, "")
    .replace(/\s*<key>com\.apple\.security\.application-groups<\/key>\s*<array>[\s\S]*?<\/array>/g, "");
  const group = resolveWidgetAppGroup({ teamId });
  if (!group) return stripped;
  const insertion = [
    "  <key>com.apple.security.application-groups</key>",
    "  <array>",
    `    <string>${group}</string>`,
    "  </array>",
    "</dict>",
  ].join("\n");
  return stripped.replace(/<\/dict>/, insertion);
}

export function planWidgetBundleSigning({
  appPath,
  identity = "-",
  appexEntitlementsPath,
  mainEntitlementsPath,
  hasCliBinary = false,
  frameworks = [],
}) {
  const isAdhoc = !identity || identity === "-";
  const commonFlags = isAdhoc ? ["--force", "--sign", "-"] : ["--force", "--sign", identity, "--timestamp", "--options", "runtime"];
  const steps = [];

  for (const fw of frameworks) {
    const target = path.join(appPath, "Contents", "Frameworks", fw);
    steps.push({ role: "framework", target, command: "codesign", args: [...commonFlags, target] });
  }
  if (hasCliBinary) {
    const cliTarget = path.join(appPath, "Contents", "MacOS", "fuyu-cli");
    steps.push({ role: "helper", target: cliTarget, command: "codesign", args: [...commonFlags, cliTarget] });
  }
  const appexTarget = path.join(appPath, WIDGET_APPEX_RELATIVE_PATH);
  steps.push({
    role: "appex",
    target: appexTarget,
    command: "codesign",
    args: [...commonFlags, "--entitlements", appexEntitlementsPath, appexTarget],
  });
  steps.push({
    role: "app",
    target: appPath,
    command: "codesign",
    args: [...commonFlags, "--entitlements", mainEntitlementsPath, appPath],
  });
  return steps;
}

function collectFilesHash(dir) {
  const hash = createHash("sha256");
  const visit = (current) => {
    const entries = readdirSync(current, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name));
    for (const entry of entries) {
      if (entry.name === "build" || entry.name === "DerivedData" || entry.name.startsWith(".")) continue;
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) visit(full);
      else if (entry.isFile()) {
        hash.update(path.relative(dir, full));
        hash.update(readFileSync(full));
      }
    }
  };
  visit(dir);
  return hash.digest("hex");
}

export function isExtensionBuilt(dir = outputDir, teamId = null) {
  const stampFile = path.join(dir, "STAMP");
  const binary = path.join(dir, WIDGET_APPEX_NAME, "Contents", "MacOS", "FuyuWidgets");
  if (!existsSync(stampFile) || !existsSync(binary) || !existsSync(projectDir)) return false;
  const expected = `${collectFilesHash(projectDir)}:${resolveWidgetAppGroup({ teamId }) ?? "dev"}`;
  return readFileSync(stampFile, "utf8").trim() === expected;
}

export function buildWidgetExtension({ force = false, teamId = process.env.APPLE_TEAM_ID ?? "", outDir = outputDir, run = spawnSync } = {}) {
  if (process.platform !== "darwin") return null;
  if (!existsSync(projectFile)) {
    throw new Error(`missing Xcode project at ${projectFile}`);
  }
  if (!force && isExtensionBuilt(outDir, teamId)) return path.join(outDir, WIDGET_APPEX_NAME);
  const group = resolveWidgetAppGroup({ teamId }) ?? "";
  const workDir = path.join(outDir, ".xcodebuild");
  rmSync(workDir, { recursive: true, force: true });
  mkdirSync(workDir, { recursive: true });
  const buildProducts = path.join(workDir, "Products");
  const derivedData = path.join(workDir, "DerivedData");
  const arch = process.arch === "x64" ? "x86_64" : "arm64";
  const result = run(
    "xcodebuild",
    [
      "-quiet",
      "-project",
      projectFile,
      "-scheme",
      "FuyuWidgets",
      "-configuration",
      "Release",
      "-arch",
      arch,
      "-derivedDataPath",
      derivedData,
      `CONFIGURATION_BUILD_DIR=${buildProducts}`,
      "CODE_SIGNING_ALLOWED=NO",
      "CODE_SIGNING_REQUIRED=NO",
      "CODE_SIGN_IDENTITY=",
      `FUYU_WIDGET_APP_GROUP=${group}`,
      "build",
    ],
    { stdio: "inherit" },
  );
  if (result.status !== 0) {
    throw new Error(`xcodebuild failed for FuyuWidgets (exit ${result.status})`);
  }
  const produced = path.join(buildProducts, WIDGET_APPEX_NAME);
  if (!existsSync(produced)) {
    throw new Error(`xcodebuild completed without producing ${produced}`);
  }
  const targetAppex = path.join(outDir, WIDGET_APPEX_NAME);
  rmSync(targetAppex, { recursive: true, force: true });
  mkdirSync(outDir, { recursive: true });
  cpSync(produced, targetAppex, { recursive: true, verbatimSymlinks: true });
  const expected = `${collectFilesHash(projectDir)}:${group || "dev"}`;
  writeFileSync(path.join(outDir, "STAMP"), `${expected}\n`);
  rmSync(workDir, { recursive: true, force: true });
  return targetAppex;
}

export function embedAndSignWidgetExtension(
  appPath,
  {
    appexSource = builtAppexPath,
    identity = process.env.APPLE_SIGNING_IDENTITY || "-",
    teamId = process.env.APPLE_TEAM_ID || "",
    baseMainEntitlementsPath = mainEntitlementsFile,
    run = spawnSync,
  } = {},
) {
  if (!existsSync(appPath)) throw new Error(`missing app bundle: ${appPath}`);
  const appexDest = path.join(appPath, WIDGET_APPEX_RELATIVE_PATH);
  if (!existsSync(appexDest)) {
    if (!existsSync(appexSource)) throw new Error(`missing built widget extension: ${appexSource}`);
    mkdirSync(path.dirname(appexDest), { recursive: true });
    cpSync(appexSource, appexDest, { recursive: true, verbatimSymlinks: true });
  }
  const group = resolveWidgetAppGroup({ teamId });
  if (group) {
    for (const plistPath of [path.join(appPath, "Contents", "Info.plist"), path.join(appexDest, "Contents", "Info.plist")]) {
      if (!existsSync(plistPath)) continue;
      const res = run("plutil", ["-replace", "FuyuWidgetAppGroup", "-string", group, plistPath], { encoding: "utf8" });
      if (res.status !== 0) {
        throw new Error(`plutil failed on ${plistPath}: ${(res.stderr || res.stdout || "").trim() || `exit ${res.status}`}`);
      }
    }
  }
  const tempDir = mkdtempSync(path.join(tmpdir(), "fuyu-widget-sign-"));
  try {
    const appexEntPath = path.join(tempDir, "FuyuWidgets.entitlements");
    const mainEntPath = path.join(tempDir, "FuyuMain.entitlements");
    writeFileSync(appexEntPath, renderWidgetExtensionEntitlements({ teamId }));
    const baseMain = readFileSync(baseMainEntitlementsPath, "utf8");
    writeFileSync(mainEntPath, renderMainAppEntitlements(baseMain, { teamId }));

    const fwDir = path.join(appPath, "Contents", "Frameworks");
    const frameworks = existsSync(fwDir)
      ? readdirSync(fwDir).filter((name) => name.endsWith(".framework") || name.endsWith(".dylib"))
      : [];
    const hasCliBinary = existsSync(path.join(appPath, "Contents", "MacOS", "fuyu-cli"));
    const steps = planWidgetBundleSigning({
      appPath,
      identity,
      appexEntitlementsPath: appexEntPath,
      mainEntitlementsPath: mainEntPath,
      hasCliBinary,
      frameworks,
    });
    for (const step of steps) {
      const res = run(step.command, step.args, { encoding: "utf8" });
      if (res.status !== 0) {
        throw new Error(`codesign failed on ${step.role} (${step.target}): ${(res.stderr || res.stdout || "").trim()}`);
      }
    }
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
  return appexDest;
}

export function verifyWidgetAppBundle(appPath, run = spawnSync) {
  const appex = path.join(appPath, WIDGET_APPEX_RELATIVE_PATH);
  const appexBin = path.join(appex, "Contents", "MacOS", "FuyuWidgets");
  if (!existsSync(appexBin) || !statSync(appexBin).isFile()) {
    return `${appPath} is missing ${WIDGET_APPEX_RELATIVE_PATH}/Contents/MacOS/FuyuWidgets`;
  }
  const appexEnt = run("codesign", ["-d", "--entitlements", ":-", appex], { encoding: "utf8" });
  const appexPlist = `${appexEnt.stdout ?? ""}${appexEnt.stderr ?? ""}`;
  if (appexEnt.status !== 0 || !appexPlist.includes("com.apple.security.app-sandbox")) {
    return `${appex} is missing com.apple.security.app-sandbox entitlement`;
  }
  const mainEnt = run("codesign", ["-d", "--entitlements", ":-", appPath], { encoding: "utf8" });
  const mainPlist = `${mainEnt.stdout ?? ""}${mainEnt.stderr ?? ""}`;
  if (mainPlist.includes("<key>com.apple.security.app-sandbox</key>")) {
    return `${appPath} must remain unsandboxed, but com.apple.security.app-sandbox was found`;
  }
  const deep = run("codesign", ["--verify", "--deep", "--strict", appPath], { encoding: "utf8" });
  if (deep.status !== 0) {
    return `codesign --verify --deep --strict rejected ${appPath}: ${(deep.stderr ?? "").trim()}`;
  }
  return null;
}

export function formatE125_18Checklist({ appPath = "src/desktop/tauri/target/release/bundle/macos/Fuyu.app" } = {}) {
  return [
    "E125.18 macOS WidgetKit Developer ID Signing & Notarization Steps:",
    "1. Export your Apple Developer ID certificate, 10-char Team ID & explicit prototype flag:",
    '   export APPLE_SIGNING_IDENTITY="Developer ID Application: <Name> (<TEAM_ID>)"',
    '   export APPLE_TEAM_ID="<TEAM_ID>"',
    "   export FUYU_ENABLE_MACOS_WIDGETS=1",
    "2. Build FuyuWidgets.appex with the real App Group (<TEAM_ID>.com.tixxin.fuyu.widgets) and opt-in bundle config:",
    '   node scripts/macos/widgetkit-extension.mjs build --force --team-id "$APPLE_TEAM_ID"',
    "   FUYU_ENABLE_MACOS_WIDGETS=1 pnpm build:exe",
    "3. (Or when signing manually) Sign inner frameworks, helpers, FuyuWidgets.appex (App Sandbox + App Group) first, then Fuyu.app (unsandboxed + App Group) without --deep:",
    `   node scripts/macos/widgetkit-extension.mjs sign "${appPath}" --identity "$APPLE_SIGNING_IDENTITY" --team-id "$APPLE_TEAM_ID"`,
    "4. Verify nested signatures and entitlements:",
    `   codesign --verify --deep --strict "${appPath}"`,
    "5. Pack DMG, sign DMG, submit to Apple notarytool and staple:",
    '   xcrun notarytool submit "<Fuyu.dmg>" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait',
    '   xcrun stapler staple "<Fuyu.dmg>"',
    `   xcrun stapler validate "${appPath}"`,
  ].join("\n");
}

function parseFlag(argv, flag) {
  const idx = argv.indexOf(flag);
  return idx >= 0 && idx + 1 < argv.length ? argv[idx + 1] : undefined;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [cmd = "build", ...rest] = process.argv.slice(2);
  try {
    if (cmd === "build") {
      const teamId = parseFlag(rest, "--team-id") ?? process.env.APPLE_TEAM_ID ?? "";
      const out = buildWidgetExtension({ force: rest.includes("--force"), teamId });
      if (out) console.log(`[widgetkit-extension] built ${path.relative(root, out)}`);
    } else if (cmd === "sign") {
      const appPath = rest.find((arg) => !arg.startsWith("--"));
      if (!appPath) throw new Error("usage: node scripts/macos/widgetkit-extension.mjs sign <Fuyu.app> [--identity <id>] [--team-id <TEAM_ID>]");
      const identity = parseFlag(rest, "--identity") ?? process.env.APPLE_SIGNING_IDENTITY ?? "-";
      const teamId = parseFlag(rest, "--team-id") ?? process.env.APPLE_TEAM_ID ?? "";
      embedAndSignWidgetExtension(path.resolve(appPath), { identity, teamId });
      const problem = verifyWidgetAppBundle(path.resolve(appPath));
      if (problem) throw new Error(problem);
      console.log(`[widgetkit-extension] signed and verified ${appPath}`);
    } else if (cmd === "verify") {
      const appPath = rest.find((arg) => !arg.startsWith("--"));
      if (!appPath) throw new Error("usage: node scripts/macos/widgetkit-extension.mjs verify <Fuyu.app>");
      const problem = verifyWidgetAppBundle(path.resolve(appPath));
      if (problem) throw new Error(problem);
      console.log(`[widgetkit-extension] verified ${appPath}`);
    } else if (cmd === "steps") {
      const appPath = parseFlag(rest, "--app");
      console.log(formatE125_18Checklist(appPath ? { appPath } : {}));
    } else {
      throw new Error("usage: node scripts/macos/widgetkit-extension.mjs build|sign|verify|steps");
    }
  } catch (error) {
    console.error(`[widgetkit-extension] ${error.message}`);
    process.exit(1);
  }
}
