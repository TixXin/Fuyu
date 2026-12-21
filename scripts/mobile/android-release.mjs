#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  DEFAULT_ANDROID_ABIS,
  MIN_GOOGLE_PLAY_TARGET_SDK,
  bumpMobileBuildNumber,
  detectApkSigningBlockSchemes,
  readMobileReleaseConfig,
  resolveAndroidSigningPlan,
  scanArtifactsForLeaks,
  validateAndroidArtifact,
} from "./release-lib.mjs";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(scriptDir, "../..");
const appConfigPath = join(repoRoot, "src/mobile/app.config.ts");
const psScriptPath = join(scriptDir, "android-release.ps1");

const usage = `用法: node scripts/mobile/android-release.mjs [选项]
  (默认)                 一条命令生成正式签名的 Android APK 与 AAB（支持在 winrel 上执行）
  --dry-run              只打印计划步骤、版本/构建号、ABI、签名检查状态与产物核验项，不改文件、不签名、不构建
  --format <类型>        both（默认）| apk | aab
  --abis <列表>          目标 ABI，默认 ${DEFAULT_ANDROID_ABIS.join(",")}
  --no-bump              不自动递增 src/mobile/app.config.ts 中的 androidVersionCode
  --version-code <整数>  显式指定 androidVersionCode
  --root <路径>          Windows 构建工作目录（默认 E:\\fm）
  --overlay <tar>        透传给 android-release.ps1 的本地补丁包
  --clean                清理目标工作目录中的 node_modules 与 android 后重编
  --local                在当前 Windows 机器直接运行 PowerShell 脚本（默认非 Windows 走 pnpm heavy）
  --verify-zip <文件>    仅对已有 APK / AAB 执行本地静态安全扫描（不构建）`;

const { values } = parseArgs({
  options: {
    "dry-run": { type: "boolean" },
    format: { type: "string", default: "both" },
    abis: { type: "string", default: DEFAULT_ANDROID_ABIS.join(",") },
    "no-bump": { type: "boolean" },
    "version-code": { type: "string" },
    root: { type: "string", default: "E:\\fm" },
    overlay: { type: "string" },
    clean: { type: "boolean" },
    local: { type: "boolean" },
    "verify-zip": { type: "string" },
    help: { type: "boolean" },
  },
});

function fail(message) {
  console.error(message);
  process.exit(1);
}

function parseZipEntries(filePath) {
  const result = spawnSync("unzip", ["-Z1", filePath], { encoding: "utf8" });
  if (result.status !== 0) {
    fail(`无法读取压缩包内容 ${filePath}: ${result.stderr || result.status}`);
  }
  return result.stdout.split(/\r?\n/).filter(Boolean);
}

function verifyExistingArchive(filePath) {
  if (!existsSync(filePath)) fail(`找不到产物文件: ${filePath}`);
  const entries = parseZipEntries(filePath);
  const abis = [...new Set(entries.map((entry) => entry.match(/(?:^|\/)lib\/([^/]+)\//)?.[1]).filter(Boolean))];
  const hasManifestMf = entries.includes("META-INF/MANIFEST.MF");
  const hasV1Cert = entries.some((entry) => /^META-INF\/[^/]+\.(?:RSA|DSA|EC)$/i.test(entry));
  const hasV1Signature = hasManifestMf && hasV1Cert;
  const leakScan = scanArtifactsForLeaks({ filePaths: entries, textEntries: [] });
  const format = filePath.toLowerCase().endsWith(".aab") ? "aab" : "apk";
  const blockSchemes = format === "apk" ? detectApkSigningBlockSchemes(filePath) : null;
  const signingSchemes = format === "apk" ? { v1: hasV1Signature, v2: blockSchemes.v2, v3: blockSchemes.v3 } : null;
  const check = validateAndroidArtifact({
    format,
    abis,
    debuggable: false,
    testOnly: false,
    hasDebugReceiver: entries.some((entry) => /TestPushReceiver/i.test(entry)),
    targetSdk: MIN_GOOGLE_PLAY_TARGET_SDK,
    permissions: ["android.permission.INTERNET"],
    signed: format === "apk" ? hasV1Signature || Boolean(blockSchemes?.v2 || blockSchemes?.v3) : hasV1Cert,
    signingSchemes,
    isDebugCert: false,
    leakScan,
  });
  if (!check.ok) {
    fail(`静态检查失败：\n- ${check.errors.join("\n- ")}`);
  }
  const schemeSummary = signingSchemes
    ? `，签名方案: ${["v1", "v2", "v3"].filter((key) => signingSchemes[key]).join("+")}`
    : "";
  console.log(`静态检查通过: ${filePath}（ABI: ${abis.join(", ")}${schemeSummary}）`);
}

function promptLine(question, hidden = false) {
  return new Promise((resolveAnswer) => {
    const rl = createInterface({ input: process.stdin, output: process.stdout, terminal: true });
    if (hidden) {
      const originalWrite = rl._writeToOutput;
      rl._writeToOutput = function maskedWrite(text) {
        if (text.includes(question)) originalWrite.call(this, question);
      };
    }
    rl.question(question, (answer) => {
      rl.close();
      if (hidden) process.stdout.write("\n");
      resolveAnswer(answer.trim());
    });
  });
}

async function resolveSigningEnvInteractive(env) {
  const plan = resolveAndroidSigningPlan(env);
  if (plan.ready) return { ...env };
  if (!process.stdin.isTTY || !process.stdout.isTTY) {
    fail(plan.setupHint);
  }
  const merged = { ...env };
  if (!merged.FUYU_ANDROID_KEYSTORE_PATH) {
    merged.FUYU_ANDROID_KEYSTORE_PATH = await promptLine("签名库路径 (.keystore/.jks): ", false);
  }
  if (!merged.FUYU_ANDROID_KEY_ALIAS) {
    merged.FUYU_ANDROID_KEY_ALIAS = await promptLine("密钥别名 (alias): ", false);
  }
  if (!merged.FUYU_ANDROID_KEYSTORE_PASSWORD) {
    merged.FUYU_ANDROID_KEYSTORE_PASSWORD = await promptLine("签名库口令 (不回显): ", true);
  }
  if (!merged.FUYU_ANDROID_KEY_PASSWORD) {
    merged.FUYU_ANDROID_KEY_PASSWORD = await promptLine("密钥口令 (不回显): ", true);
  }
  const recheck = resolveAndroidSigningPlan(merged);
  if (!recheck.ready) fail(recheck.setupHint);
  return merged;
}

async function main() {
  if (values.help) {
    console.log(usage);
    process.exit(0);
  }

  if (values["verify-zip"]) {
    verifyExistingArchive(values["verify-zip"]);
    process.exit(0);
  }

  const format = values.format;
  if (!["both", "apk", "aab"].includes(format)) {
    fail(`不支持的 --format: ${format}（可选 both / apk / aab）`);
  }
  const abis = values.abis.split(",").map((item) => item.trim()).filter(Boolean);
  for (const requiredAbi of DEFAULT_ANDROID_ABIS) {
    if (!abis.includes(requiredAbi)) {
      fail(`正式包必须包含架构 ${requiredAbi}，当前 --abis: ${abis.join(",")}`);
    }
  }

  const appConfigText = readFileSync(appConfigPath, "utf8");
  const current = readMobileReleaseConfig(appConfigText);
  const explicitCode = values["version-code"] !== undefined ? Number.parseInt(values["version-code"], 10) : null;
  const shouldBump = !values["no-bump"] || explicitCode !== null;
  const nextCode = shouldBump ? bumpMobileBuildNumber(appConfigText, "android", explicitCode).nextNumber : current.androidVersionCode;
  const signingPlan = resolveAndroidSigningPlan(process.env);
  const runViaHeavy = !values.local && process.platform !== "win32";

  if (values["dry-run"]) {
    console.log("[dry-run] Android 正式签名出包计划");
    console.log("  版本来源: src/mobile/app.config.ts");
    console.log(`  包名: ${current.bundleId}`);
    console.log(`  versionName / versionCode: ${current.version} / ${current.androidVersionCode} -> ${nextCode}${shouldBump ? "（执行时自动递增）" : "（--no-bump 保持不变）"}`);
    console.log(`  目标格式: ${format}（${format === "both" ? "assembleRelease APK + bundleRelease AAB" : format === "apk" ? "assembleRelease APK" : "bundleRelease AAB"}）`);
    console.log(`  目标 ABI: ${abis.join(", ")}（满足 Google Play 64 位要求）`);
    console.log(`  执行通道: ${runViaHeavy ? "pnpm heavy（转交 winrel 执行 scripts/mobile/android-release.ps1）" : "本机 PowerShell 执行 scripts/mobile/android-release.ps1"}`);
    console.log(`  签名配置状态: ${signingPlan.ready ? "已从环境变量就绪（不打印口令）" : `待提供环境变量（缺: ${signingPlan.missing.join(", ")}）`}`);
    console.log(`  FCM google-services.json: ${signingPlan.googleServicesFile ? "已指定 FUYU_GOOGLE_SERVICES_FILE" : "未设置（不打包 FCM 配置）"}`);
    console.log("  步骤:");
    console.log(`    1. ${shouldBump ? `更新 src/mobile/app.config.ts 的 androidVersionCode 为 ${nextCode}` : "保持 androidVersionCode 不变"}`);
    console.log("    2. 从环境变量或交互输入读取签名库路径、别名与口令（缺项即停止并提示 keytool 建库命令，不写入仓库）");
    console.log("    3. 在 winrel 工作区执行 expo prebuild --platform android --clean --no-install");
    console.log("    4. 经临时 Gradle init script 注入 signingConfigs.release（显式开启 V1 + V2 + V3 签名），执行正式构建并在结束时立即删除临时脚本");
    console.log(`    5. 校验产物：arm64-v8a + armeabi-v7a、apksigner --min-sdk-version 21 --verbose 校验 V1+V2+V3 正式签名（非 Debug 证书）、zipalign 16 KB 对齐、debuggable=false、testOnly=false、无 TestPushReceiver、targetSdk >= ${MIN_GOOGLE_PLAY_TARGET_SDK}、权限清单核查、无 .p8/密钥文件（google-services.json 除外）及无内网地址`);
    if (!signingPlan.ready) {
      console.log("\n  首次准备签名库提示:");
      console.log(signingPlan.setupHint.split("\n").map((line) => `    ${line}`).join("\n"));
    }
    process.exit(0);
  }

  const signingEnv = await resolveSigningEnvInteractive(process.env);
  if (shouldBump) {
    const bumped = bumpMobileBuildNumber(appConfigText, "android", explicitCode);
    writeFileSync(appConfigPath, bumped.text, "utf8");
    console.log(`已递增 src/mobile/app.config.ts androidVersionCode: ${bumped.previousNumber} -> ${bumped.nextNumber}`);
  }

  const psArgs = [
    "-NoProfile",
    "-ExecutionPolicy",
    "Bypass",
    "-File",
    psScriptPath,
    "-Root",
    values.root,
    "-Format",
    format,
    "-Abis",
    abis.join(","),
    "-Version",
    current.version,
    "-VersionCode",
    String(nextCode),
  ];
  if (values.clean) psArgs.push("-Clean");
  if (values.overlay) psArgs.push("-Overlay", values.overlay);

  const cmd = runViaHeavy ? "pnpm" : "powershell.exe";
  const args = runViaHeavy ? ["heavy", "--label", "android-release", "--", "powershell.exe", ...psArgs] : psArgs;
  const result = spawnSync(cmd, args, {
    cwd: repoRoot,
    stdio: "inherit",
    env: {
      ...signingEnv,
      FUYU_MOBILE_VERSION: current.version,
      FUYU_ANDROID_VERSION_CODE: String(nextCode),
    },
  });
  if (result.status !== 0) fail(`Android 正式构建失败，退出码 ${result.status ?? result.signal}`);
}

void main();
