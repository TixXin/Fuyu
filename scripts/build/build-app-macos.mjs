import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, renameSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import { mainCheckout, targetDir } from "./build-dirs.mjs";
import { backgroundBuildEnv } from "./build-load.mjs";
import { embedAndSignWidgetExtension, verifyWidgetAppBundle } from "../macos/widgetkit-extension.mjs";
import { LOCAL_OVERLAY, verifyShippedResources } from "../plugins-v3/release-resources.mjs";

export const APP_NAME = "Fuyu.app";

export function installApp(source, applications = path.join(homedir(), "Applications")) {
  mkdirSync(applications, { recursive: true });
  const app = path.join(applications, APP_NAME);
  const incoming = `${app}.new`;
  const outgoing = `${app}.old`;
  rmSync(incoming, { recursive: true, force: true });
  rmSync(outgoing, { recursive: true, force: true });
  cpSync(source, incoming, { recursive: true, verbatimSymlinks: true });
  if (existsSync(app)) renameSync(app, outgoing);
  try {
    renameSync(incoming, app);
  } catch (error) {
    if (existsSync(outgoing) && !existsSync(app)) renameSync(outgoing, app);
    throw error;
  }
  rmSync(outgoing, { recursive: true, force: true });
  return app;
}

export const BUNDLE_CONFIG = "src/desktop/tauri/tauri.bundle-macos.conf.json";
export const BUILD_APP_ARGS = Object.freeze(["tauri", "build", "--bundles", "app", "--config", BUNDLE_CONFIG, "--config", LOCAL_OVERLAY]);

export function signingEnv(env = process.env) {
  return { APPLE_SIGNING_IDENTITY: env.APPLE_SIGNING_IDENTITY || "-" };
}

export function checkBuiltApp(bundle, run = spawnSync, { requireWidgetExtension = false } = {}) {
  try {
    verifyShippedResources(path.join(bundle, "Contents", "Resources"));
  } catch (error) {
    return error.message;
  }
  if (requireWidgetExtension) {
    const widgetProblem = verifyWidgetAppBundle(bundle, run);
    if (widgetProblem) return widgetProblem;
  }
  const verify = run("codesign", ["--verify", "--deep", "--strict", bundle], { encoding: "utf8" });
  if (verify.status !== 0) return `codesign could not verify ${bundle}: ${(verify.stderr ?? "").trim() || `exit ${verify.status}`}`;
  return null;
}

export function buildApp(releaseDir) {
  const bundle = path.join(releaseDir, "bundle", "macos", APP_NAME);
  const env = { ...process.env, CARGO_TARGET_DIR: targetDir(mainCheckout()), ...signingEnv(), ...backgroundBuildEnv() };
  const status = spawnSync(
    `node scripts/macos/mediaremote-adapter.mjs && node scripts/macos/widgetkit-extension.mjs build && pnpm ${BUILD_APP_ARGS.join(" ")}`,
    {
      shell: true,
      stdio: "inherit",
      env,
    },
  ).status;
  if (status !== 0 || !existsSync(bundle)) {
    console.error("[build:exe] the build failed; ~/Applications is unchanged.");
    return 1;
  }
  try {
    embedAndSignWidgetExtension(bundle, {
      identity: env.APPLE_SIGNING_IDENTITY,
      teamId: env.APPLE_TEAM_ID ?? "",
    });
  } catch (error) {
    console.error(`[build:exe] ${error.message}; ~/Applications is unchanged.`);
    return 1;
  }
  const problem = checkBuiltApp(bundle, spawnSync, { requireWidgetExtension: true });
  if (problem) {
    console.error(`[build:exe] ${problem}; ~/Applications is unchanged.`);
    return 1;
  }
  if (process.env.FUYU_SYNC_SHORTCUT !== "1") {
    console.log(`[build:exe] built ${bundle}; ~/Applications is unchanged (set FUYU_SYNC_SHORTCUT=1 to install it there).`);
    return 0;
  }
  const app = installApp(bundle);
  console.log(`[build:exe] built ${bundle} and installed it as ${app}. A running island keeps running; the next start uses the new build.`);
  return 0;
}
