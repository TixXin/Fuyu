import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import {
  WIDGET_APPEX_RELATIVE_PATH,
  WIDGET_BUNDLE_ID,
  buildWidgetExtension,
  embedAndSignWidgetExtension,
  formatE125_18Checklist,
  planWidgetBundleSigning,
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
  assert.match(checklist, /FuyuWidgets\.appex/);
  assert.match(checklist, /notarytool/);
  assert.match(checklist, /stapler/);
});

test("macOS end-to-end bundle embeds FuyuWidgets.appex in Contents/PlugIns and passes codesign --verify --deep --strict", { skip: process.platform !== "darwin" }, () => {
  const scratch = mkdtempSync(path.join(tmpdir(), "fuyu-widget-app-e2e-"));
  try {
    const appex = buildWidgetExtension({ force: false });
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
