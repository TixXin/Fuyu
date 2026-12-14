import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  BUNDLE_ID,
  MIN_GOOGLE_PLAY_TARGET_SDK,
  NOTIFY_BUNDLE_ID,
  REQUIRED_IOS_USAGE_KEYS,
  buildExportOptionsPlist,
  bumpMobileBuildNumber,
  findDevMenuMarkers,
  findIntranetUrls,
  isForbiddenArtifactFile,
  readMobileReleaseConfig,
  resolveAndroidSigningPlan,
  scanArtifactsForLeaks,
  validateAndroidArtifact,
  validateIosArchiveContents,
} from "../../../scripts/mobile/release-lib.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const appConfigPath = resolve(root, "src/mobile/app.config.ts");

function baseIosInput(overrides = {}) {
  const appPlist = {
    CFBundleIdentifier: BUNDLE_ID,
    CFBundleShortVersionString: "0.1.0",
    CFBundleVersion: "2",
    UIDeviceFamily: [1],
    ...Object.fromEntries(REQUIRED_IOS_USAGE_KEYS.map((key) => [key, "Usage explanation"])),
  };
  return {
    expectedVersion: "0.1.0",
    expectedBuild: 2,
    appPlist,
    extPlist: {
      CFBundleIdentifier: NOTIFY_BUNDLE_ID,
      CFBundleShortVersionString: "0.1.0",
      CFBundleVersion: "2",
    },
    hasMainBundle: true,
    privacyManifest: {
      NSPrivacyTracking: false,
      NSPrivacyCollectedDataTypes: [
        {
          NSPrivacyCollectedDataType: "NSPrivacyCollectedDataTypeDeviceID",
          NSPrivacyCollectedDataTypeLinked: false,
          NSPrivacyCollectedDataTypeTracking: false,
          NSPrivacyCollectedDataTypePurposes: ["NSPrivacyCollectedDataTypePurposeAppFunctionality"],
        },
      ],
    },
    signingAuthority: "Authority=Apple Distribution: Example Developer (ABCDE12345)",
    entitlements: {
      "keychain-access-groups": ["ABCDE12345.com.tixxin.fuyu.mobile.shared"],
    },
    devMenuMarkers: [],
    leakScan: { ok: true, forbiddenFiles: [], intranetHits: [] },
    ...overrides,
  };
}

function baseAndroidInput(overrides = {}) {
  return {
    format: "aab",
    abis: ["armeabi-v7a", "arm64-v8a"],
    debuggable: false,
    hasDebugReceiver: false,
    targetSdk: MIN_GOOGLE_PLAY_TARGET_SDK,
    permissions: ["android.permission.INTERNET", "android.permission.POST_NOTIFICATIONS"],
    signed: true,
    isDebugCert: false,
    leakScan: { ok: true, forbiddenFiles: [], intranetHits: [] },
    ...overrides,
  };
}

test("readMobileReleaseConfig reads real app.config.ts single source of truth and privacy manifest flags", () => {
  const text = readFileSync(appConfigPath, "utf8");
  const cfg = readMobileReleaseConfig(text);
  assert.equal(cfg.bundleId, BUNDLE_ID);
  assert.match(cfg.version, /^\d+\.\d+\.\d+/);
  assert.ok(Number.isInteger(cfg.iosBuildNumber) && cfg.iosBuildNumber >= 1);
  assert.ok(Number.isInteger(cfg.androidVersionCode) && cfg.androidVersionCode >= 1);
  assert.equal(cfg.supportsTablet, false);
  assert.equal(cfg.orientation, "portrait");
  assert.equal(cfg.hasCollectedDataTypes, true);
  assert.equal(cfg.hasTrackingFalse, true);
});

test("bumpMobileBuildNumber increments ios and android build numbers independently without mutating other fields", () => {
  const sample = `const release = {\n  version: "0.1.0",\n  iosBuildNumber: 4,\n  androidVersionCode: 7,\n};`;
  const ios = bumpMobileBuildNumber(sample, "ios");
  assert.equal(ios.previousNumber, 4);
  assert.equal(ios.nextNumber, 5);
  assert.equal(readMobileReleaseConfig(ios.text).iosBuildNumber, 5);
  assert.equal(readMobileReleaseConfig(ios.text).androidVersionCode, 7);

  const android = bumpMobileBuildNumber(sample, "android", 12);
  assert.equal(android.previousNumber, 7);
  assert.equal(android.nextNumber, 12);
  assert.equal(readMobileReleaseConfig(android.text).androidVersionCode, 12);
  assert.equal(readMobileReleaseConfig(android.text).iosBuildNumber, 4);
});

test("scanArtifactsForLeaks rejects .p8, keystores, service accounts, .env, and intranet URLs while allowing google-services.json", () => {
  assert.equal(isForbiddenArtifactFile("res/raw/google-services.json"), false);
  assert.equal(isForbiddenArtifactFile("Payload/Fuyu.app/AuthKey_ABC123.p8"), true);
  assert.equal(isForbiddenArtifactFile("assets/fuyu-mobile-upload.keystore"), true);
  assert.equal(isForbiddenArtifactFile("assets/fcm.json"), true);
  assert.equal(isForbiddenArtifactFile("assets/firebase-service-account.json"), true);
  assert.equal(isForbiddenArtifactFile(".env.production"), true);

  const scan = scanArtifactsForLeaks({
    filePaths: ["res/raw/google-services.json", "Payload/Fuyu.app/apns.p8", "assets/grant_secret"],
    textEntries: [
      { path: "main.jsbundle", text: 'const ok = "https://fuyu.ing/privacy"; const bad = "wss://192.168.1.10:8787/ws"; const dev = "http://localhost:8081";' },
    ],
  });
  assert.equal(scan.ok, false);
  assert.deepEqual(scan.forbiddenFiles, ["Payload/Fuyu.app/apns.p8", "assets/grant_secret"]);
  assert.equal(scan.intranetHits.length, 2);
  assert.deepEqual(findIntranetUrls("https://fuyu.ing/privacy https://github.com/TixXin/fuyu"), []);
});

test("validateIosArchiveContents passes clean archive and catches mismatched extension build, missing privacy manifest, dev menu, and wrong cert", () => {
  assert.equal(validateIosArchiveContents(baseIosInput()).ok, true);

  const bad = validateIosArchiveContents(
    baseIosInput({
      appPlist: {
        ...baseIosInput().appPlist,
        UIDeviceFamily: [1, 2],
      },
      extPlist: { CFBundleIdentifier: NOTIFY_BUNDLE_ID, CFBundleShortVersionString: "0.1.0", CFBundleVersion: "1" },
      privacyManifest: { NSPrivacyTracking: true, NSPrivacyCollectedDataTypes: [] },
      signingAuthority: "Authority=Apple Development: Dev (ABCDE12345)",
      devMenuMarkers: findDevMenuMarkers("EXDevLauncher"),
      leakScan: { ok: false, forbiddenFiles: ["apns.p8"], intranetHits: [{ path: "main.jsbundle", url: "http://10.0.0.5:8787" }] },
    }),
  );
  assert.equal(bad.ok, false);
  assert.ok(bad.errors.some((e) => e.includes("UIDeviceFamily")));
  assert.ok(bad.errors.some((e) => e.includes("不一致")));
  assert.ok(bad.errors.some((e) => e.includes("NSPrivacyTracking")));
  assert.ok(bad.errors.some((e) => e.includes("NSPrivacyCollectedDataTypeDeviceID")));
  assert.ok(bad.errors.some((e) => e.includes("Apple Distribution")));
  assert.ok(bad.errors.some((e) => e.includes("开发菜单")));
  assert.ok(bad.errors.some((e) => e.includes("apns.p8")));
  assert.ok(bad.errors.some((e) => e.includes("10.0.0.5")));
});

test("validateAndroidArtifact passes clean release AAB and catches x86_64-only, debuggable, TestPushReceiver, low targetSdk, and debug cert", () => {
  assert.equal(validateAndroidArtifact(baseAndroidInput()).ok, true);

  const bad = validateAndroidArtifact(
    baseAndroidInput({
      format: "apk",
      abis: ["x86_64"],
      debuggable: true,
      hasDebugReceiver: true,
      targetSdk: 33,
      signed: true,
      isDebugCert: true,
    }),
  );
  assert.equal(bad.ok, false);
  assert.ok(bad.errors.some((e) => e.includes("arm64-v8a")));
  assert.ok(bad.errors.some((e) => e.includes("debuggable")));
  assert.ok(bad.errors.some((e) => e.includes("TestPushReceiver")));
  assert.ok(bad.errors.some((e) => e.includes("targetSdk")));
  assert.ok(bad.errors.some((e) => e.includes("Debug")));
});

test("resolveAndroidSigningPlan fails cleanly when env vars are missing and never leaks password values", () => {
  const missing = resolveAndroidSigningPlan({});
  assert.equal(missing.ready, false);
  assert.equal(missing.missing.length, 4);
  assert.match(missing.setupHint, /keytool -genkeypair/);

  const ready = resolveAndroidSigningPlan({
    FUYU_ANDROID_KEYSTORE_PATH: "/secure/fuyu.keystore",
    FUYU_ANDROID_KEY_ALIAS: "fuyu-mobile",
    FUYU_ANDROID_KEYSTORE_PASSWORD: "super-secret-store-pass",
    FUYU_ANDROID_KEY_PASSWORD: "super-secret-key-pass",
  });
  assert.equal(ready.ready, true);
  assert.equal(JSON.stringify(ready).includes("super-secret"), false);
});

test("buildExportOptionsPlist validates 10-char team ID and outputs app-store-connect plist", () => {
  const xml = buildExportOptionsPlist({ teamId: "ABCDE12345" });
  assert.match(xml, /<string>app-store-connect<\/string>/);
  assert.match(xml, /<string>ABCDE12345<\/string>/);
  assert.throws(() => buildExportOptionsPlist({ teamId: "bad" }));
});

test("ios-release.mjs --app-store --dry-run and android-release.mjs --dry-run exit 0 without modifying app.config.ts", () => {
  const before = readFileSync(appConfigPath, "utf8");

  const iosOut = execFileSync(process.execPath, [resolve(root, "scripts/mobile/ios-release.mjs"), "--app-store", "--dry-run"], {
    cwd: root,
    encoding: "utf8",
    env: { ...process.env, FUYU_APPLE_TEAM_ID: "ABCDE12345" },
  });
  assert.match(iosOut, /\[dry-run\] iOS App Store \/ TestFlight/);
  assert.match(iosOut, /supportsTablet=false/);
  assert.match(iosOut, /默认不上传/);

  const androidOut = execFileSync(process.execPath, [resolve(root, "scripts/mobile/android-release.mjs"), "--dry-run"], {
    cwd: root,
    encoding: "utf8",
    env: {
      PATH: process.env.PATH ?? "",
      HOME: process.env.HOME ?? "",
      USERPROFILE: process.env.USERPROFILE ?? "",
      SystemRoot: process.env.SystemRoot ?? "",
    },
  });
  assert.match(androidOut, /\[dry-run\] Android 正式签名出包计划/);
  assert.match(androidOut, /arm64-v8a/);
  assert.match(androidOut, /keytool -genkeypair/);

  const after = readFileSync(appConfigPath, "utf8");
  assert.equal(after, before);
});
