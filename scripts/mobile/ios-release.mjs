#!/usr/bin/env node
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const app = join(dirname(fileURLToPath(import.meta.url)), "../../src/mobile");
const bundleId = "com.tixxin.fuyu.mobile";
const usage = `用法: node scripts/mobile/ios-release.mjs [选项]
  (默认)                 编真机 Release 包，装到连着的 iPhone 并打开
  --device <UDID>        连着几台手机时指定一台
  --simulator            编模拟器 Release 包
  --install <模拟器>     和 --simulator 一起用，装进指定的模拟器（名字或 UDID）
  --no-install           只编不装
  --clean                先删掉原生工程重新生成
  --team <Team ID>       签名团队；默认读 FUYU_APPLE_TEAM_ID 或 Xcode 里登录的团队`;

const { values } = parseArgs({
  options: {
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

function signingTeam() {
  const named = values.team ?? process.env.FUYU_APPLE_TEAM_ID;
  if (named) return named;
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

function requireDevelopmentIdentity() {
  if (!read("security", ["find-identity", "-v", "-p", "codesigning"]).includes("Apple Development")) {
    fail("钥匙串里没有 Apple Development 证书。这个脚本不新建证书，先在 Xcode 里处理。");
  }
}

if (values.help) {
  console.log(usage);
  process.exit(0);
}
if (process.platform !== "darwin") fail("iOS 包只能在 Mac 上编");

const simulator = Boolean(values.simulator);
const team = signingTeam();
const udid = simulator ? null : phone();
if (!simulator) requireDevelopmentIdentity();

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
  run("xcrun", ["devicectl", "device", "process", "launch", "--device", udid, "--terminate-existing", bundleId]);
}
