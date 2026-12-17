#!/usr/bin/env node
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  BUNDLE_ID,
  buildExportOptionsPlist,
  bumpMobileBuildNumber,
  findDevMenuMarkers,
  readMobileReleaseConfig,
  scanArtifactsForLeaks,
  validateIosArchiveContents,
} from "./release-lib.mjs";

const app = join(dirname(fileURLToPath(import.meta.url)), "../../src/mobile");
const appConfigPath = join(app, "app.config.ts");
const usage = `用法: node scripts/mobile/ios-release.mjs [选项]
  (默认)                 编真机 Release 包，装到连着的 iPhone 并打开
  --app-store            一条命令归档 (.xcarchive) 并导出 App Store / TestFlight 用 .ipa，做全套上架检查
  --dry-run              与 --app-store 一起用：只打印计划步骤与版本号，不改文件、不归档、不碰钥匙串
  --no-bump              归档时不自动递增 src/mobile/app.config.ts 中的 iosBuildNumber
  --build-number <整数>  显式指定 iOS 构建号（覆盖自动递增）
  --out <目录>           归档与 .ipa 输出目录（默认 src/mobile/ios/build/app-store）
  --upload               可选：导出并通过检查后，调用用户本机登录态上传（不读取也不保存任何口令）
  --device <UDID>        连着几台手机时指定一台（非 --app-store 模式）
  --simulator            编模拟器 Release 包（非 --app-store 模式）
  --install <模拟器>     和 --simulator 一起用，装进指定的模拟器（名字或 UDID）
  --no-install           只编不装（非 --app-store 模式）
  --clean                先删掉原生工程重新生成
  --team <Team ID>       签名团队；默认读 FUYU_APPLE_TEAM_ID 或 Xcode 里登录的团队`;

const { values } = parseArgs({
  options: {
    "app-store": { type: "boolean" },
    "dry-run": { type: "boolean" },
    "no-bump": { type: "boolean" },
    "build-number": { type: "string" },
    out: { type: "string" },
    upload: { type: "boolean" },
    device: { type: "string" },
    simulator: { type: "boolean" },
    install: { type: "string" },
    "no-install": { type: "boolean" },
    clean: { type: "boolean" },
    team: { type: "string" },
    help: { type: "boolean" },
  },
});

function fail(message) {
  console.error(message);
  process.exit(1);
}

function read(command, args) {
  return execFileSync(command, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

function run(command, args, options = {}) {
  console.log(`> ${command} ${args.join(" ")}`);
  const result = spawnSync(command, args, { stdio: "inherit", cwd: app, ...options });
  if (result.status !== 0) fail(`${command} 失败，退出码 ${result.status ?? result.signal}`);
}

function readPlistJson(plistPath) {
  return JSON.parse(read("plutil", ["-convert", "json", "-o", "-", plistPath]));
}

function walkFiles(rootDir, baseDir = rootDir) {
  const out = [];
  for (const entry of readdirSync(rootDir)) {
    const full = join(rootDir, entry);
    const stat = statSync(full);
    if (stat.isDirectory()) out.push(...walkFiles(full, baseDir));
    else out.push(relative(baseDir, full));
  }
  return out;
}

function signingTeam(allowPlaceholder = false) {
  const named = values.team ?? process.env.FUYU_APPLE_TEAM_ID;
  if (named) return named;
  if (allowPlaceholder) return "<TEAM_ID_FROM_XCODE_OR_ENV>";
  let text = "";
  try {
    text = read("defaults", ["read", "com.apple.dt.Xcode", "IDEProvisioningTeamByIdentifier"]);
  } catch {
    text = "";
  }
  const teams = [...new Set([...text.matchAll(/teamID = "?([A-Z0-9]{10})"?;/g)].map((match) => match[1]))];
  if (teams.length === 1) return teams[0];
  return fail(teams.length ? `Xcode 里有多个团队（${teams.join(", ")}），用 --team 指定` : "找不到签名团队：在 Xcode → Settings → Accounts 登录，或用 --team 指定");
}

function phone() {
  const folder = mkdtempSync(join(tmpdir(), "fuyu-devices-"));
  const file = join(folder, "devices.json");
  read("xcrun", ["devicectl", "list", "devices", "--json-output", file]);
  const list = JSON.parse(readFileSync(file, "utf8")).result.devices;
  rmSync(folder, { recursive: true, force: true });
  const phones = list.filter((item) => item.hardwareProperties?.reality === "physical" && item.hardwareProperties?.platform === "iOS" && item.connectionProperties?.pairingState === "paired");
  if (values.device) return values.device;
  if (phones.length === 1) return phones[0].hardwareProperties.udid;
  return fail(phones.length ? `连着 ${phones.length} 台手机，用 --device <UDID> 指定` : "没有找到已配对的 iPhone：插上手机或让它和 Mac 在同一个 Wi‑Fi");
}

function hasIdentity(label) {
  return read("security", ["find-identity", "-v", "-p", "codesigning"]).includes(label);
}

function requireIdentity(label) {
  if (!hasIdentity(label)) {
    fail(`钥匙串里没有 ${label} 证书。这个脚本不新建证书，先在 Xcode → Settings → Accounts 里处理。`);
  }
}

function readSigningDetails(appPath) {
  const signingInfo = spawnSync("codesign", ["-dv", "--verbose=4", appPath], { encoding: "utf8" });
  const authority = `${signingInfo.stdout ?? ""}\n${signingInfo.stderr ?? ""}`;
  const entXml = read("codesign", ["-d", "--entitlements", ":-", appPath]);
  const tempPlist = join(mkdtempSync(join(tmpdir(), "fuyu-ent-")), "ent.plist");
  writeFileSync(tempPlist, entXml);
  const entitlements = readPlistJson(tempPlist);
  rmSync(dirname(tempPlist), { recursive: true, force: true });
  return { signingAuthority: authority, entitlements };
}

function verifyAppStoreProduct(appPath, ipaPath, version, buildNumber, expectedSupportsTablet) {
  const appPlist = readPlistJson(join(appPath, "Info.plist"));
  const extPath = join(appPath, "PlugIns/FuyuNotify.appex");
  const extPlist = existsSync(join(extPath, "Info.plist")) ? readPlistJson(join(extPath, "Info.plist")) : {};
  const privacyPath = join(appPath, "PrivacyInfo.xcprivacy");
  const privacyManifest = existsSync(privacyPath) ? readPlistJson(privacyPath) : null;
  const mainBundlePath = join(appPath, "main.jsbundle");
  const hasMainBundle = existsSync(mainBundlePath);
  const { signingAuthority, entitlements } = readSigningDetails(appPath);

  const filePaths = walkFiles(appPath);
  const ipaEntries = read("unzip", ["-Z1", ipaPath]).split("\n").filter(Boolean);
  const textEntries = [
    { path: "Info.plist", text: JSON.stringify(appPlist) },
    { path: "PlugIns/FuyuNotify.appex/Info.plist", text: JSON.stringify(extPlist) },
  ];
  const devMenuMarkers = [...findDevMenuMarkers(JSON.stringify(appPlist))];
  const binaryPath = join(appPath, appPlist.CFBundleExecutable ?? "Fuyu");
  if (existsSync(binaryPath) && readFileSync(binaryPath, "latin1").includes("EXDevLauncher")) devMenuMarkers.push("EXDevLauncher");
  if (hasMainBundle) textEntries.push({ path: "main.jsbundle", text: readFileSync(mainBundlePath, "latin1") });
  const leakScan = scanArtifactsForLeaks({ filePaths: [...filePaths, ...ipaEntries], textEntries });
  const check = validateIosArchiveContents({
    expectedVersion: version,
    expectedBuild: buildNumber,
    expectedSupportsTablet,
    appPlist,
    extPlist,
    hasMainBundle,
    privacyManifest,
    signingAuthority,
    entitlements,
    devMenuMarkers: [...new Set(devMenuMarkers)],
    leakScan,
  });
  if (!check.ok) {
    fail(`App Store 产物校验失败：\n- ${check.errors.join("\n- ")}`);
  }
}

function runAppStoreFlow() {
  const dryRun = Boolean(values["dry-run"]);
  const appConfigText = readFileSync(appConfigPath, "utf8");
  const current = readMobileReleaseConfig(appConfigText);
  const explicitBuild = values["build-number"] !== undefined ? Number.parseInt(values["build-number"], 10) : null;
  const shouldBump = !values["no-bump"] || explicitBuild !== null;
  const nextBuild = shouldBump ? bumpMobileBuildNumber(appConfigText, "ios", explicitBuild).nextNumber : current.iosBuildNumber;
  const outDir = values.out ?? join(app, "ios/build/app-store");
  const archivePath = join(outDir, `Fuyu-${current.version}-${nextBuild}.xcarchive`);
  const exportDir = join(outDir, `export-${current.version}-${nextBuild}`);
  const team = signingTeam(dryRun);

  if (dryRun) {
    console.log("[dry-run] iOS App Store / TestFlight 归档与导出计划");
    console.log(`  版本来源: src/mobile/app.config.ts`);
    console.log(`  Bundle ID: ${current.bundleId}（扩展 ${current.bundleId}.notify）`);
    console.log(`  版本 / 构建号: ${current.version} / ${current.iosBuildNumber} -> ${nextBuild}${shouldBump ? "（执行时自动递增）" : "（--no-bump 保持不变）"}`);
    console.log(`  签名团队: ${team}`);
    console.log(`  设备支持: ${current.supportsTablet ? "iPhone + iPad（需提供 iPad 截图）" : "仅 iPhone（supportsTablet=false，iPad 兼容模式，无需 iPad 截图）"}，方向: ${current.orientation ?? "未知"}`);
    console.log(`  隐私清单配置: NSPrivacyCollectedDataTypes=${current.hasCollectedDataTypes} NSPrivacyTracking=false:${current.hasTrackingFalse}`);
    console.log(`  输出归档: ${archivePath}`);
    console.log(`  导出目录: ${exportDir}`);
    console.log("  步骤:");
    console.log("    1. 看钥匙串有没有 Apple Distribution 证书；没有就由 Xcode 自动签名处理（不读口令）");
    console.log(`    2. ${shouldBump ? `更新 src/mobile/app.config.ts 的 iosBuildNumber 为 ${nextBuild}` : "保持 iosBuildNumber 不变"}`);
    console.log("    3. 运行 npx expo prebuild --platform ios --clean（注入 FUYU_IOS_BUILD_NUMBER 与 FUYU_APPLE_TEAM_ID）");
    console.log("    4. 运行 xcodebuild archive（Release / generic/platform=iOS / 同步主 App 与 FuyuNotify 扩展版本与构建号）");
    console.log("    5. 生成临时 ExportOptions.plist（method=app-store-connect）并运行 xcodebuild -exportArchive 输出 .ipa");
    console.log("    6. 扫描产物：签名证书、共享钥匙串组、设备族（仅 iPhone）、PrivacyInfo.xcprivacy、权限说明、无开发菜单、无 .p8/密钥文件、无内网或本地地址");
    console.log(`    7. 上传步骤：${values.upload ? "已指定 --upload，将调用本机 Xcode / Transporter 登录态上传（不读取也不保存口令）" : "默认不上传；校验通过后请用 Xcode Organizer 或 Apple Transporter 上传，或显式传 --upload"}`);
    process.exit(0);
  }

  if (process.platform !== "darwin") fail("iOS 归档只能在 Mac 上执行");
  if (!hasIdentity("Apple Distribution")) console.log("钥匙串里没有 Apple Distribution 证书：交给 Xcode 自动签名（-allowProvisioningUpdates）用账号里的发布证书，导出后照常校验签名。");

  if (shouldBump) {
    const bumped = bumpMobileBuildNumber(appConfigText, "ios", explicitBuild);
    writeFileSync(appConfigPath, bumped.text, "utf8");
    console.log(`已递增 src/mobile/app.config.ts iosBuildNumber: ${bumped.previousNumber} -> ${bumped.nextNumber}`);
  }

  const env = {
    ...process.env,
    LANG: "en_US.UTF-8",
    LC_ALL: "en_US.UTF-8",
    FUYU_APPLE_TEAM_ID: team,
    FUYU_MOBILE_VERSION: current.version,
    FUYU_IOS_BUILD_NUMBER: String(nextBuild),
    FUYU_STORE_BUILD: "1",
    CI: "1",
  };
  if (!existsSync(join(app, "node_modules"))) run("pnpm", ["install", "--frozen-lockfile"], { env });
  run("npx", ["expo", "prebuild", "--platform", "ios", "--clean"], { env });

  run(
    "xcodebuild",
    [
      "-workspace", "Fuyu.xcworkspace",
      "-scheme", "Fuyu",
      "-configuration", "Release",
      "-sdk", "iphoneos",
      "-destination", "generic/platform=iOS",
      "-archivePath", archivePath,
      "-allowProvisioningUpdates",
      "CODE_SIGN_STYLE=Automatic",
      `DEVELOPMENT_TEAM=${team}`,
      `MARKETING_VERSION=${current.version}`,
      `CURRENT_PROJECT_VERSION=${nextBuild}`,
      "archive",
    ],
    { cwd: join(app, "ios"), env },
  );

  const exportTemp = mkdtempSync(join(tmpdir(), "fuyu-ios-export-"));
  const exportPlistPath = join(exportTemp, "ExportOptions.plist");
  writeFileSync(exportPlistPath, buildExportOptionsPlist({ teamId: team, method: "app-store-connect" }), "utf8");
  try {
    run(
      "xcodebuild",
      [
        "-exportArchive",
        "-archivePath", archivePath,
        "-exportPath", exportDir,
        "-exportOptionsPlist", exportPlistPath,
        "-allowProvisioningUpdates",
      ],
      { cwd: join(app, "ios"), env },
    );
  } finally {
    rmSync(exportTemp, { recursive: true, force: true });
  }

  const ipaFile = readdirSync(exportDir).find((name) => name.endsWith(".ipa"));
  if (!ipaFile) fail(`导出目录里找不到 .ipa: ${exportDir}`);
  const ipaPath = join(exportDir, ipaFile);
  const unpacked = mkdtempSync(join(tmpdir(), "fuyu-ipa-"));
  try {
    run("unzip", ["-q", ipaPath, "-d", unpacked], { env });
    verifyAppStoreProduct(join(unpacked, "Payload/Fuyu.app"), ipaPath, current.version, nextBuild, current.supportsTablet === true);
  } finally {
    rmSync(unpacked, { recursive: true, force: true });
  }
  console.log(`校验通过，App Store IPA: ${ipaPath}`);

  if (!values.upload) {
    console.log("默认不自动上传。请用 Xcode Organizer / Apple Transporter 上传此 IPA，或重新运行并加 --upload。");
    process.exit(0);
  }
  run("open", ["-a", "Transporter", ipaPath], { env });
  console.log("已用 Apple Transporter 打开导出包，请使用你本机的 Apple ID 登录态点击交付（脚本不读也不存任何口令）。");
  process.exit(0);
}

if (values.help) {
  console.log(usage);
  process.exit(0);
}

if (values["app-store"] || values["dry-run"]) {
  runAppStoreFlow();
}

if (process.platform !== "darwin") fail("iOS 包只能在 Mac 上编");

const simulator = Boolean(values.simulator);
const team = signingTeam();
const udid = simulator ? null : phone();
if (!simulator) requireIdentity("Apple Development");

const env = { ...process.env, LANG: "en_US.UTF-8", LC_ALL: "en_US.UTF-8", FUYU_APPLE_TEAM_ID: team, CI: "1" };
if (!existsSync(join(app, "node_modules"))) run("pnpm", ["install", "--frozen-lockfile"], { env });
run("npx", ["expo", "prebuild", "--platform", "ios", ...(values.clean ? ["--clean"] : [])], { env });

const sdk = simulator ? "iphonesimulator" : "iphoneos";
const target = simulator
  ? ["-destination", "generic/platform=iOS Simulator", "ARCHS=arm64", "CODE_SIGN_IDENTITY=-", "CODE_SIGNING_ALLOWED=YES"]
  : ["-destination", `id=${udid}`, "-allowProvisioningUpdates", "CODE_SIGN_STYLE=Automatic", `DEVELOPMENT_TEAM=${team}`];
run("xcodebuild", ["-workspace", "Fuyu.xcworkspace", "-scheme", "Fuyu", "-configuration", "Release", "-sdk", sdk, "-derivedDataPath", "build/release", "-quiet", ...target, "build"], { cwd: join(app, "ios"), env });

const product = join(app, "ios/build/release/Build/Products", `Release-${sdk}`, "Fuyu.app");
for (const needed of ["main.jsbundle", "PlugIns/FuyuNotify.appex"]) {
  if (!existsSync(join(product, needed))) fail(`包里缺 ${needed}: ${product}`);
}
console.log(`Release 包: ${product}`);

if (values["no-install"] || (simulator && !values.install)) process.exit(0);
if (simulator) {
  run("xcrun", ["simctl", "install", values.install, product]);
} else {
  run("xcrun", ["devicectl", "device", "install", "app", "--device", udid, product]);
  run("xcrun", ["devicectl", "device", "process", "launch", "--device", udid, "--terminate-existing", BUNDLE_ID]);
}
