import { closeSync, fstatSync, openSync, readFileSync, readSync } from "node:fs";
import { basename } from "node:path";

export const BUNDLE_ID = "com.tixxin.fuyu.mobile";
export const NOTIFY_BUNDLE_ID = `${BUNDLE_ID}.notify`;
export const SHARED_KEYCHAIN_SUFFIX = `${BUNDLE_ID}.shared`;
export const MIN_GOOGLE_PLAY_TARGET_SDK = 35;
export const DEFAULT_ANDROID_ABIS = ["armeabi-v7a", "arm64-v8a"];
const APK_SIG_BLOCK_MAGIC = Buffer.from("APK Sig Block 42", "ascii");
const APK_SIG_V2_ID = 0x7109871a;
const APK_SIG_V3_ID = 0xf05368c0;

export const REQUIRED_IOS_USAGE_KEYS = [
  "NSLocalNetworkUsageDescription",
  "NSCameraUsageDescription",
  "NSPhotoLibraryUsageDescription",
  "NSMicrophoneUsageDescription",
  "NSSpeechRecognitionUsageDescription",
];

const ALLOWED_KEY_FILES = new Set(["google-services.json"]);

const FORBIDDEN_FILE_PATTERNS = [
  /\.p8$/i,
  /\.p12$/i,
  /\.jks$/i,
  /\.keystore$/i,
  /\.pem$/i,
  /\.key$/i,
  /\.mobileprovision$/i,
  /^grant_secret/i,
  /^fcm\.json$/i,
  /service[-_]?account.*\.json$/i,
  /^\.env(\..+)?$/i,
  /keystore\.properties$/i,
  /AuthKey_[A-Z0-9]+\.p8$/i,
];

const INTRANET_URL_PATTERNS = [
  /\b(?:https?|wss?):\/\/(?:127\.0\.0\.1|localhost|0\.0\.0\.0)(?::\d+)?\b/gi,
  /\b(?:https?|wss?):\/\/10(?:\.\d{1,3}){3}(?::\d+)?\b/gi,
  /\b(?:https?|wss?):\/\/192\.168(?:\.\d{1,3}){2}(?::\d+)?\b/gi,
  /\b(?:https?|wss?):\/\/172\.(?:1[6-9]|2\d|3[01])(?:\.\d{1,3}){2}(?::\d+)?\b/gi,
  /\b(?:https?|wss?):\/\/100\.(?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])(?:\.\d{1,3}){2}(?::\d+)?\b/gi,
  /\b(?:https?|wss?):\/\/[a-z0-9-]+\.local(?::\d+)?\b/gi,
  /\b(?:https?|wss?):\/\/[^/\s"']+:8081\b/gi,
];

const DEV_MENU_PATTERNS = [
  /EXDevLauncher/i,
  /exp\+fuyu-mobile/i,
  /expo-development-client/i,
  /RCTDevMenu/i,
  /_expo\._tcp/i,
];

export function readMobileReleaseConfig(appConfigText) {
  const versionMatch = appConfigText.match(/version:\s*"([^"]+)"/);
  const iosMatch = appConfigText.match(/iosBuildNumber:\s*(\d+)/);
  const androidMatch = appConfigText.match(/androidVersionCode:\s*(\d+)/);
  const bundleMatch = appConfigText.match(/const\s+bundleIdentifier\s*=\s*"([^"]+)"/);
  const tabletMatch = appConfigText.match(/supportsTablet:\s*(true|false)/);
  const orientationMatch = appConfigText.match(/orientation:\s*"([^"]+)"/);
  if (!versionMatch || !iosMatch || !androidMatch) {
    throw new Error("无法从 src/mobile/app.config.ts 读取 release 版本号与构建号（需要 version / iosBuildNumber / androidVersionCode）");
  }
  return {
    version: versionMatch[1],
    iosBuildNumber: Number.parseInt(iosMatch[1], 10),
    androidVersionCode: Number.parseInt(androidMatch[1], 10),
    bundleId: bundleMatch ? bundleMatch[1] : BUNDLE_ID,
    supportsTablet: tabletMatch ? tabletMatch[1] === "true" : null,
    orientation: orientationMatch ? orientationMatch[1] : null,
    hasCollectedDataTypes: appConfigText.includes("NSPrivacyCollectedDataTypes"),
    hasTrackingFalse: /NSPrivacyTracking:\s*false/.test(appConfigText),
  };
}

export function bumpMobileBuildNumber(appConfigText, platform, explicitNumber = null) {
  const current = readMobileReleaseConfig(appConfigText);
  const field = platform === "ios" ? "iosBuildNumber" : platform === "android" ? "androidVersionCode" : null;
  if (!field) throw new Error(`未知平台: ${platform}`);
  const prev = current[field];
  const next = explicitNumber !== null ? Number(explicitNumber) : prev + 1;
  if (!Number.isInteger(next) || next < 1) {
    throw new Error(`构建号必须是正整数，收到: ${explicitNumber}`);
  }
  const pattern = new RegExp(`(${field}:\\s*)\\d+`);
  if (!pattern.test(appConfigText)) {
    throw new Error(`在 app.config.ts 中找不到 ${field}`);
  }
  return {
    version: current.version,
    previousNumber: prev,
    nextNumber: next,
    text: appConfigText.replace(pattern, `$1${next}`),
  };
}

export function isForbiddenArtifactFile(entryPath) {
  const name = basename(String(entryPath).replace(/\\/g, "/"));
  if (!name || ALLOWED_KEY_FILES.has(name.toLowerCase())) return false;
  return FORBIDDEN_FILE_PATTERNS.some((pattern) => pattern.test(name));
}

export function findIntranetUrls(text) {
  if (!text) return [];
  const found = new Set();
  for (const pattern of INTRANET_URL_PATTERNS) {
    const matches = String(text).match(pattern);
    if (matches) {
      for (const hit of matches) found.add(hit);
    }
  }
  return [...found];
}

export function findDevMenuMarkers(text) {
  if (!text) return [];
  const found = [];
  for (const pattern of DEV_MENU_PATTERNS) {
    if (pattern.test(text)) found.push(pattern.source);
  }
  return found;
}

export function scanArtifactsForLeaks({ filePaths = [], textEntries = [] }) {
  const forbiddenFiles = [];
  const intranetHits = [];
  for (const entryPath of filePaths) {
    if (/(^|\/)embedded\.mobileprovision$/.test(entryPath)) continue;
    if (isForbiddenArtifactFile(entryPath)) forbiddenFiles.push(entryPath);
  }
  for (const { path, text } of textEntries) {
    const urls = findIntranetUrls(text);
    for (const url of urls) intranetHits.push({ path, url });
  }
  return {
    ok: forbiddenFiles.length === 0 && intranetHits.length === 0,
    forbiddenFiles,
    intranetHits,
  };
}

export function buildExportOptionsPlist({ teamId, method = "app-store-connect" }) {
  if (!teamId || !/^[A-Z0-9]{10}$/.test(teamId)) {
    throw new Error(`无效的 Apple Team ID: ${teamId}`);
  }
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">',
    "<dict>",
    "  <key>destination</key>",
    "  <string>export</string>",
    "  <key>method</key>",
    `  <string>${method}</string>`,
    "  <key>signingStyle</key>",
    "  <string>automatic</string>",
    "  <key>stripSwiftSymbols</key>",
    "  <true/>",
    "  <key>teamID</key>",
    `  <string>${teamId}</string>`,
    "  <key>uploadSymbols</key>",
    "  <true/>",
    "</dict>",
    "</plist>",
    "",
  ].join("\n");
}

export function validateIosArchiveContents(input) {
  const errors = [];
  const {
    expectedVersion,
    expectedBuild,
    expectedSupportsTablet = false,
    appPlist = {},
    extPlist = {},
    hasMainBundle = false,
    privacyManifest = null,
    signingAuthority = "",
    entitlements = {},
    devMenuMarkers = [],
    leakScan = { ok: true, forbiddenFiles: [], intranetHits: [] },
  } = input;

  if (appPlist.CFBundleIdentifier !== BUNDLE_ID) {
    errors.push(`主 App Bundle ID 不对: 期望 ${BUNDLE_ID}，实际 ${appPlist.CFBundleIdentifier ?? "缺失"}`);
  }
  if (appPlist.CFBundleShortVersionString !== String(expectedVersion)) {
    errors.push(`主 App 版本号不对: 期望 ${expectedVersion}，实际 ${appPlist.CFBundleShortVersionString ?? "缺失"}`);
  }
  if (String(appPlist.CFBundleVersion ?? "") !== String(expectedBuild)) {
    errors.push(`主 App 构建号不对: 期望 ${expectedBuild}，实际 ${appPlist.CFBundleVersion ?? "缺失"}`);
  }
  if (extPlist.CFBundleIdentifier !== NOTIFY_BUNDLE_ID) {
    errors.push(`通知扩展 Bundle ID 不对: 期望 ${NOTIFY_BUNDLE_ID}，实际 ${extPlist.CFBundleIdentifier ?? "缺失"}`);
  }
  if (extPlist.CFBundleShortVersionString !== String(expectedVersion) || String(extPlist.CFBundleVersion ?? "") !== String(expectedBuild)) {
    errors.push(`通知扩展版本/构建号（${extPlist.CFBundleShortVersionString}/${extPlist.CFBundleVersion}）与主 App（${expectedVersion}/${expectedBuild}）不一致`);
  }
  if (!hasMainBundle) {
    errors.push("缺少 main.jsbundle（未正确打入 Release JS 包）");
  }
  if (!privacyManifest) {
    errors.push("缺少 PrivacyInfo.xcprivacy 隐私清单");
  } else {
    if (privacyManifest.NSPrivacyTracking !== false) {
      errors.push("PrivacyInfo.xcprivacy 中 NSPrivacyTracking 必须为 false");
    }
    const collected = Array.isArray(privacyManifest.NSPrivacyCollectedDataTypes) ? privacyManifest.NSPrivacyCollectedDataTypes : [];
    const hasDeviceId = collected.some((item) => item?.NSPrivacyCollectedDataType === "NSPrivacyCollectedDataTypeDeviceID");
    if (!hasDeviceId) {
      errors.push("PrivacyInfo.xcprivacy 缺少 NSPrivacyCollectedDataTypeDeviceID 声明");
    }
  }
  for (const key of REQUIRED_IOS_USAGE_KEYS) {
    if (typeof appPlist[key] !== "string" || appPlist[key].trim().length === 0) {
      errors.push(`Info.plist 缺少权限说明 ${key}`);
    }
  }
  if (expectedSupportsTablet === false && Array.isArray(appPlist.UIDeviceFamily)) {
    const families = appPlist.UIDeviceFamily.map((item) => Number(item));
    if (families.includes(2)) {
      errors.push(`Info.plist 的 UIDeviceFamily 包含 iPad（2），与 supportsTablet=false 不一致: [${families.join(", ")}]`);
    }
  }
  if (!/(Apple Distribution|iPhone Distribution)/i.test(signingAuthority)) {
    errors.push(`签名证书不是发布证书（需要 Apple Distribution），当前: ${signingAuthority || "未签"}`);
  }
  const groups = Array.isArray(entitlements["keychain-access-groups"]) ? entitlements["keychain-access-groups"] : [];
  if (!groups.some((group) => String(group).endsWith(SHARED_KEYCHAIN_SUFFIX))) {
    errors.push(`缺少共享钥匙串访问组 *${SHARED_KEYCHAIN_SUFFIX}`);
  }
  if (devMenuMarkers.length > 0) {
    errors.push(`Release 包里检测到开发菜单/开发客户端痕迹: ${devMenuMarkers.join(", ")}`);
  }
  if (!leakScan.ok) {
    if (leakScan.forbiddenFiles.length > 0) {
      errors.push(`包里包含禁止打包的密钥或环境文件: ${leakScan.forbiddenFiles.join(", ")}`);
    }
    if (leakScan.intranetHits.length > 0) {
      errors.push(`包里检测到本地/内网地址: ${leakScan.intranetHits.map((hit) => `${hit.path} -> ${hit.url}`).join("; ")}`);
    }
  }
  return { ok: errors.length === 0, errors };
}

export function parseApksignerVerifyOutput(output) {
  const text = String(output ?? "");
  return {
    verifies: /^\s*Verifies\b/m.test(text),
    v1: /Verified using v1 scheme \(JAR signing\):\s*true/i.test(text),
    v2: /Verified using v2 scheme \(APK Signature Scheme v2\):\s*true/i.test(text),
    v3: /Verified using v3 scheme \(APK Signature Scheme v3\):\s*true/i.test(text),
    isDebugCert: /CN=Android Debug/i.test(text),
  };
}

export function detectApkSigningBlockSchemes(filePath) {
  const fd = openSync(filePath, "r");
  try {
    const fileSize = fstatSync(fd).size;
    if (fileSize < 22) return { v2: false, v3: false };
    const tailLen = Math.min(fileSize, 65557);
    const tail = Buffer.alloc(tailLen);
    readSync(fd, tail, 0, tailLen, fileSize - tailLen);
    let eocdPos = -1;
    for (let i = tailLen - 22; i >= 0; i -= 1) {
      if (tail.readUInt32LE(i) === 0x06054b50 && i + 22 + tail.readUInt16LE(i + 20) === tailLen) {
        eocdPos = i;
        break;
      }
    }
    if (eocdPos < 0) return { v2: false, v3: false };
    const cdOffset = tail.readUInt32LE(eocdPos + 16);
    if (cdOffset < 32 || cdOffset > fileSize) return { v2: false, v3: false };
    const footer = Buffer.alloc(24);
    readSync(fd, footer, 0, 24, cdOffset - 24);
    if (!footer.subarray(8, 24).equals(APK_SIG_BLOCK_MAGIC)) return { v2: false, v3: false };
    const blockSize = Number(footer.readBigUInt64LE(0));
    const blockStart = cdOffset - blockSize - 8;
    if (!Number.isSafeInteger(blockStart) || blockStart < 0 || blockSize < 24 || blockSize > 16 * 1024 * 1024) return { v2: false, v3: false };
    const block = Buffer.alloc(blockSize + 8);
    readSync(fd, block, 0, block.length, blockStart);
    if (Number(block.readBigUInt64LE(0)) !== blockSize) return { v2: false, v3: false };
    let v2 = false;
    let v3 = false;
    for (let pos = 8, end = block.length - 24; pos + 12 <= end; ) {
      const pairLen = Number(block.readBigUInt64LE(pos));
      if (!Number.isSafeInteger(pairLen) || pairLen < 4 || pos + 8 + pairLen > end) break;
      const id = block.readUInt32LE(pos + 8);
      if (id === APK_SIG_V2_ID) v2 = true;
      if (id === APK_SIG_V3_ID) v3 = true;
      pos += 8 + pairLen;
    }
    return { v2, v3 };
  } finally {
    closeSync(fd);
  }
}

export function validateAndroidArtifact(input) {
  const errors = [];
  const {
    format = "apk",
    abis = [],
    debuggable = false,
    testOnly = false,
    hasDebugReceiver = false,
    targetSdk = 0,
    permissions = [],
    signed = false,
    signingSchemes = null,
    isDebugCert = false,
    leakScan = { ok: true, forbiddenFiles: [], intranetHits: [] },
  } = input;
  const label = format.toUpperCase();

  for (const requiredAbi of DEFAULT_ANDROID_ABIS) {
    if (!abis.includes(requiredAbi)) errors.push(`${label} 缺少必需架构 ${requiredAbi}，当前 ABI: ${abis.join(", ") || "无"}`);
  }
  if (debuggable) errors.push(`${label} 开启了 android:debuggable=true，不可用于正式发布`);
  if (testOnly) errors.push(`${label} 开启了 android:testOnly=true，普通用户无法安装`);
  if (hasDebugReceiver) errors.push(`${label} 包含仅供调试的 TestPushReceiver`);
  if (!Number.isInteger(targetSdk) || targetSdk < MIN_GOOGLE_PLAY_TARGET_SDK) {
    errors.push(`${label} targetSdk=${targetSdk} 低于 Google Play 要求（至少 ${MIN_GOOGLE_PLAY_TARGET_SDK}）`);
  }
  if (!permissions.includes("android.permission.INTERNET")) errors.push(`${label} 权限清单缺少 android.permission.INTERNET`);
  if (!signed) errors.push(`${label} 未通过正式签名校验`);
  if (format === "apk" && signingSchemes) {
    if (!signingSchemes.v1) errors.push("APK 缺少 V1 (JAR) 签名，部分国产 ROM 安装器会报缺乏开发者证书");
    if (!signingSchemes.v2) errors.push("APK 缺少 V2 签名");
    if (signingSchemes.v3 === false) errors.push("APK 缺少 V3 签名");
  }
  if (isDebugCert) errors.push(`${label} 使用了 Android Debug 调试证书签名`);
  if (!leakScan.ok) {
    if (leakScan.forbiddenFiles.length > 0) errors.push(`${label} 包含禁止打包的密钥或环境文件: ${leakScan.forbiddenFiles.join(", ")}`);
    if (leakScan.intranetHits.length > 0) {
      errors.push(`${label} 检测到本地/内网地址: ${leakScan.intranetHits.map((hit) => `${hit.path} -> ${hit.url}`).join("; ")}`);
    }
  }
  return { ok: errors.length === 0, errors };
}

export function resolveAndroidSigningPlan(env = process.env) {
  const keystorePath = String(env.FUYU_ANDROID_KEYSTORE_PATH ?? "").trim();
  const keyAlias = String(env.FUYU_ANDROID_KEY_ALIAS ?? "").trim();
  const hasStorePassword = String(env.FUYU_ANDROID_KEYSTORE_PASSWORD ?? "").length > 0;
  const hasKeyPassword = String(env.FUYU_ANDROID_KEY_PASSWORD ?? "").length > 0;
  const googleServicesFile = String(env.FUYU_GOOGLE_SERVICES_FILE ?? "").trim();

  const missing = [];
  if (!keystorePath) missing.push("FUYU_ANDROID_KEYSTORE_PATH");
  if (!keyAlias) missing.push("FUYU_ANDROID_KEY_ALIAS");
  if (!hasStorePassword) missing.push("FUYU_ANDROID_KEYSTORE_PASSWORD");
  if (!hasKeyPassword) missing.push("FUYU_ANDROID_KEY_PASSWORD");

  return {
    ready: missing.length === 0,
    keystorePath,
    keyAlias,
    hasStorePassword,
    hasKeyPassword,
    googleServicesFile,
    missing,
    setupHint: [
      "未提供完整的 Android 正式签名环境变量，已停止构建。",
      "首次生成正式签名库（请保存在仓库外并离线备份，切勿提交到 Git）：",
      "  keytool -genkeypair -v -storetype PKCS12 -keystore ~/fuyu-mobile-upload.keystore -alias fuyu-mobile -keyalg RSA -keysize 2048 -validity 10000",
      "然后在当前终端设置环境变量（或在交互终端直接运行按提示输入口令）：",
      "  FUYU_ANDROID_KEYSTORE_PATH=/路径/fuyu-mobile-upload.keystore",
      "  FUYU_ANDROID_KEY_ALIAS=fuyu-mobile",
      "  FUYU_ANDROID_KEYSTORE_PASSWORD=<签名库口令>",
      "  FUYU_ANDROID_KEY_PASSWORD=<密钥口令>",
      "详见 docs/releases/mobile/owner-steps.md 与 docs/releases/mobile/build-and-release-checklist.md。",
    ].join("\n"),
  };
}

export function readReleaseConfigFile(appConfigPath) {
  return readMobileReleaseConfig(readFileSync(appConfigPath, "utf8"));
}
