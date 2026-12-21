import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { adaptViewForSurface } from "@fuyu/plugin-view";
import { buildMacosWeatherView } from "../../plugins/v3/official/weather/src/macosWidget.ts";
import {
  WIDGET_APPEX_RELATIVE_PATH,
  WIDGET_BUNDLE_ID,
  buildWidgetExtension,
  embedAndSignWidgetExtension,
  formatE125_18Checklist,
  planWidgetBundleSigning,
  projectDir,
  renderMainAppEntitlements,
  renderWidgetExtensionEntitlements,
  resolveWidgetAppGroup,
  verifyWidgetAppBundle,
} from "../../scripts/macos/widgetkit-extension.mjs";

test("resolveWidgetAppGroup formats <TEAM_ID>.com.tixxin.fuyu.widgets only for real team IDs", () => {
  assert.equal(WIDGET_BUNDLE_ID, "com.tixxin.fuyu.widgets");
  assert.equal(WIDGET_APPEX_RELATIVE_PATH, "Contents/PlugIns/FuyuWidgets.appex");
  assert.equal(resolveWidgetAppGroup({ teamId: "ABCDE12345" }), "ABCDE12345.com.tixxin.fuyu.widgets");
  assert.equal(resolveWidgetAppGroup({ teamId: "" }), null);
  assert.equal(resolveWidgetAppGroup({ teamId: "TEAM_ID" }), null);
  assert.equal(resolveWidgetAppGroup({}), null);
  assert.throws(() => resolveWidgetAppGroup({ teamId: "bad/team" }), /invalid Apple Team ID/);
});

test("entitlements keep appex sandboxed and main app unsandboxed, adding App Group only when signed with a Team ID", () => {
  const baseMain = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.automation.apple-events</key>
  <true/>
  <key>com.apple.security.cs.disable-library-validation</key>
  <true/>
  <key>com.apple.security.device.audio-input</key>
  <true/>
</dict>
</plist>`;

  const devAppex = renderWidgetExtensionEntitlements({ teamId: null });
  assert.match(devAppex, /<key>com\.apple\.security\.app-sandbox<\/key>\s*<true\/>/);
  assert.doesNotMatch(devAppex, /application-groups/);

  const prodAppex = renderWidgetExtensionEntitlements({ teamId: "9X8Y7Z6W5V" });
  assert.match(prodAppex, /<key>com\.apple\.security\.app-sandbox<\/key>\s*<true\/>/);
  assert.match(prodAppex, /<string>9X8Y7Z6W5V\.com\.tixxin\.fuyu\.widgets<\/string>/);

  const devMain = renderMainAppEntitlements(baseMain, { teamId: null });
  assert.doesNotMatch(devMain, /app-sandbox/);
  assert.doesNotMatch(devMain, /application-groups/);
  assert.match(devMain, /com\.apple\.security\.automation\.apple-events/);

  const prodMain = renderMainAppEntitlements(baseMain, { teamId: "9X8Y7Z6W5V" });
  assert.doesNotMatch(prodMain, /app-sandbox/);
  assert.match(prodMain, /<string>9X8Y7Z6W5V\.com\.tixxin\.fuyu\.widgets<\/string>/);
  assert.match(prodMain, /com\.apple\.security\.cs\.disable-library-validation/);
});

test("planWidgetBundleSigning strictly signs inner items and FuyuWidgets.appex before outer Fuyu.app without --deep", () => {
  const appPath = "/tmp/Fuyu.app";
  const steps = planWidgetBundleSigning({
    appPath,
    identity: "Developer ID Application: Example (9X8Y7Z6W5V)",
    appexEntitlementsPath: "/tmp/appex.entitlements",
    mainEntitlementsPath: "/tmp/main.entitlements",
    hasCliBinary: true,
    frameworks: ["MediaRemoteAdapter.framework"],
  });

  const expectedAppex = path.join(appPath, WIDGET_APPEX_RELATIVE_PATH);
  const targets = steps.map((step) => step.target);
  const appexIndex = targets.indexOf(expectedAppex);
  const mainIndex = targets.indexOf(appPath);
  assert.ok(appexIndex >= 0, "must sign FuyuWidgets.appex");
  assert.equal(mainIndex, steps.length - 1, "outer Fuyu.app must be signed last");
  assert.ok(appexIndex < mainIndex, "FuyuWidgets.appex must be signed strictly before Fuyu.app");

  for (const step of steps) {
    assert.ok(!step.args.includes("--deep"), `codesign step for ${step.target} must never pass --deep`);
  }
  assert.ok(steps[appexIndex].args.includes("/tmp/appex.entitlements"));
  assert.ok(steps[appexIndex].args.includes("runtime"));
  assert.ok(steps[mainIndex].args.includes("/tmp/main.entitlements"));

  const adhocSteps = planWidgetBundleSigning({
    appPath,
    identity: "-",
    appexEntitlementsPath: "/tmp/appex-dev.entitlements",
    mainEntitlementsPath: "/tmp/main-dev.entitlements",
    hasCliBinary: false,
    frameworks: [],
  });
  assert.equal(adhocSteps.length, 2);
  assert.equal(adhocSteps[0].target, expectedAppex);
  assert.equal(adhocSteps[1].target, appPath);
  assert.ok(!adhocSteps[0].args.includes("--timestamp"));

  const checklist = formatE125_18Checklist({ appPath });
  assert.match(checklist, /FUYU_ENABLE_MACOS_WIDGETS=1/);
  assert.match(checklist, /FuyuWidgets\.appex/);
  assert.match(checklist, /notarytool/);
  assert.match(checklist, /stapler/);
});

test("embedAndSignWidgetExtension aborts immediately when plutil fails to inject FuyuWidgetAppGroup", () => {
  const scratch = mkdtempSync(path.join(tmpdir(), "fuyu-widget-plutil-"));
  try {
    const appDir = path.join(scratch, "Fuyu.app");
    mkdirSync(path.join(appDir, "Contents", "MacOS"), { recursive: true });
    writeFileSync(path.join(appDir, "Contents", "Info.plist"), "<plist></plist>");
    const appexSrc = path.join(scratch, "FuyuWidgets.appex");
    mkdirSync(path.join(appexSrc, "Contents", "MacOS"), { recursive: true });
    writeFileSync(path.join(appexSrc, "Contents", "Info.plist"), "<plist></plist>");
    writeFileSync(path.join(appexSrc, "Contents", "MacOS", "FuyuWidgets"), "bin");

    assert.throws(
      () =>
        embedAndSignWidgetExtension(appDir, {
          appexSource: appexSrc,
          identity: "-",
          teamId: "9X8Y7Z6W5V",
          run: (cmd) => (cmd === "plutil" ? { status: 1, stderr: "invalid plist" } : { status: 0, stdout: "", stderr: "" }),
        }),
      /plutil failed/,
    );
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

test("macOS end-to-end bundle embeds FuyuWidgets.appex in Contents/PlugIns and passes codesign --verify --deep --strict", { skip: process.platform !== "darwin" }, () => {
  const scratch = mkdtempSync(path.join(tmpdir(), "fuyu-widget-app-e2e-"));
  try {
    const tempOut = path.join(scratch, "widget-out");
    const appex = buildWidgetExtension({ force: false, outDir: tempOut });
    assert.ok(appex && existsSync(appex), "expected built FuyuWidgets.appex");

    const appDir = path.join(scratch, "Fuyu.app");
    const macosDir = path.join(appDir, "Contents", "MacOS");
    mkdirSync(macosDir, { recursive: true });
    writeFileSync(
      path.join(appDir, "Contents", "Info.plist"),
      [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
        '<plist version="1.0"><dict>',
        "<key>CFBundleExecutable</key><string>fuyu</string>",
        "<key>CFBundleIdentifier</key><string>com.tixxin.fuyu</string>",
        "<key>CFBundleName</key><string>Fuyu</string>",
        "<key>CFBundlePackageType</key><string>APPL</string>",
        "<key>CFBundleShortVersionString</key><string>0.3.19</string>",
        "<key>CFBundleVersion</key><string>1</string>",
        "</dict></plist>",
      ].join("\n"),
    );
    const stubC = path.join(scratch, "stub.c");
    writeFileSync(stubC, "int main(void) { return 0; }\n");
    const compiled = spawnSync("xcrun", ["clang", stubC, "-o", path.join(macosDir, "fuyu")], { encoding: "utf8" });
    assert.equal(compiled.status, 0, compiled.stderr);

    const embedded = embedAndSignWidgetExtension(appDir, { appexSource: appex, identity: "-" });
    assert.equal(embedded, path.join(appDir, WIDGET_APPEX_RELATIVE_PATH));
    assert.equal(existsSync(path.join(embedded, "Contents", "MacOS", "FuyuWidgets")), true);
    assert.equal(verifyWidgetAppBundle(appDir), null);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

test("macOS Swift SharedWidgetStore decodes real simulated @fuyu/weather snapshot and timeline via FUYU_WIDGET_SHARED_DIR", { skip: process.platform !== "darwin" }, () => {
  const scratch = mkdtempSync(path.join(tmpdir(), "fuyu-widget-swift-sim-"));
  try {
    const sharedDir = path.join(scratch, "shared");
    mkdirSync(path.join(sharedDir, "cards"), { recursive: true });
    writeFileSync(path.join(sharedDir, ".widget-secret"), "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n");

    const bj = { id: "bj", name: "北京", region: "北京", country: "中国", latitude: 39.9, longitude: 116.4, timezone: "Asia/Shanghai" };
    const weatherDoc = buildMacosWeatherView(
      {
        config: { cities: [bj], activeCityId: "bj", units: "celsius", refreshMinutes: 30 },
        activeCityId: "bj",
        place: bj,
        primaryPlace: bj,
        forecast: null,
        primaryForecast: {
          now: "2026-12-20T18:00",
          current: { temp: 21.6, feels: 20.1, humidity: 35, wind: 10, code: 0, day: 1, mm: 0 },
          hourly: [
            { time: "2026-12-20T19:00", temp: 19.8, code: 1, pop: 10, day: 0 },
            { time: "2026-12-20T20:00", temp: 18.2, code: 2, pop: 30, day: 0 },
          ],
          daily: [],
          soon: [],
        },
        aqi: null,
        primaryAqi: null,
        fetchedAt: 1_797_800_000_000,
        sourceUsed: "open-meteo",
        fallbackFrom: null,
        loading: false,
        problem: null,
        updatedAt: 1_797_800_000_000,
      },
      "zh-CN",
      1_797_800_000_000,
    );

    const cardKey = "fuyu__weather--now-a1b2c3d4";
    const variants = {
      small: adaptViewForSurface(weatherDoc, "macos-widget", { size: "small", locale: "zh-CN" }).view,
      medium: adaptViewForSurface(weatherDoc, "macos-widget", { size: "medium", locale: "zh-CN" }).view,
      large: adaptViewForSurface(weatherDoc, "macos-widget", { size: "large", locale: "zh-CN" }).view,
    };
    writeFileSync(
      path.join(sharedDir, "index.json"),
      JSON.stringify({
        version: 1,
        updatedAtMs: 1_797_800_000_000,
        cards: [{ key: cardKey, pluginId: "@fuyu/weather", pluginName: "天气", cardId: "now", title: "北京", subtitle: "晴", removed: false, updatedAtMs: 1_797_800_000_000 }],
      }),
    );
    writeFileSync(
      path.join(sharedDir, "cards", `${cardKey}.json`),
      JSON.stringify({
        version: 1,
        key: cardKey,
        pluginId: "@fuyu/weather",
        pluginName: "天气",
        cardId: "now",
        status: "active",
        locale: "zh-CN",
        updatedAtMs: 1_797_800_000_000,
        variants,
      }),
    );

    const probeSwift = path.join(scratch, "probe.swift");
    const probeBin = path.join(scratch, "probe");
    writeFileSync(
      probeSwift,
      [
        "import Foundation",
        "@main struct Probe {",
        "  static func main() {",
        "    let cards = SharedWidgetStore.loadIndexCards()",
        "    guard cards.count == 1, let loaded = SharedWidgetStore.loadCard(key: cards[0].key) else { exit(2) }",
        "    guard loaded.key != SharedWidgetStore.sampleWeatherKey else { exit(3) }",
        "    guard let timeline = loaded.variants.small.timeline, timeline.count == 2 else { exit(4) }",
        "    guard SharedWidgetStore.loadWidgetSecret()?.count == 64 else { exit(5) }",
        '    print("\\(loaded.pluginId)|\\(timeline.count)|\\(Int64(timeline[0].at.date.timeIntervalSince1970 * 1000))")',
        "  }",
        "}",
      ].join("\n"),
    );

    const sourcesDir = path.join(projectDir, "Sources");
    const compiled = spawnSync(
      "xcrun",
      ["swiftc", "-parse-as-library", path.join(sourcesDir, "SnapshotModels.swift"), path.join(sourcesDir, "SharedStore.swift"), probeSwift, "-o", probeBin],
      { encoding: "utf8" },
    );
    assert.equal(compiled.status, 0, compiled.stderr);

    const ran = spawnSync(probeBin, [], {
      encoding: "utf8",
      env: { ...process.env, FUYU_WIDGET_SHARED_DIR: sharedDir },
    });
    assert.equal(ran.status, 0, ran.stderr || ran.stdout);
    assert.equal(ran.stdout.trim(), `@fuyu/weather|2|${Date.UTC(2026, 11, 20, 11, 0, 0)}`);
    assert.equal(readdirSync(sharedDir).includes(".widget-secret"), true);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});
