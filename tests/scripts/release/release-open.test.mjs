import assert from "node:assert/strict";
import test from "node:test";
import { onlyVersionBump, skipsRustMacos } from "../../../scripts/release/open-pr.mjs";

const cargoToml = (version, extra = "") => `[package]\nname = "fuyu"\nversion = "${version}"\nedition = "2021"\n\n[dependencies]\nserde = "1"\n${extra}`;
const cargoLock = (fuyu, serde) => `[[package]]\nname = "fuyu"\nversion = "${fuyu}"\ndependencies = [\n "serde",\n]\n\n[[package]]\nname = "serde"\nversion = "${serde}"\n`;
const packageJson = (version, extra = "") => `{\n  "name": "fuyu",\n  "version": "${version}",\n  "scripts": {${extra}}\n}\n`;

const releaseOnly = [
  "package.json",
  "src/desktop/tauri/tauri.conf.json",
  "src/desktop/tauri/Cargo.toml",
  "src/desktop/tauri/Cargo.lock",
  "docs/releases/v1.2.0-beta.1.md",
  "docs/assets/community/wechat-group.png",
  "src/desktop/ui/windows/settings/searchIndex.json",
  "src/desktop/ui/windows/settings/whatsNewIndex.json",
  "tests/regression/snapshots/release/version-history.html",
];

test("a version file counts as a bump only when the version is all that changed", () => {
  assert.equal(onlyVersionBump("cargo", cargoToml("1.1.0"), cargoToml("1.2.0-beta.1")), true);
  assert.equal(onlyVersionBump("cargo", cargoToml("1.1.0"), cargoToml("1.2.0-beta.1", "tokio = \"1\"\n")), false, "a new dependency changes what rust-macos builds");
  assert.equal(onlyVersionBump("cargoLock", cargoLock("1.1.0", "1.0.200"), cargoLock("1.2.0-beta.1", "1.0.200")), true);
  assert.equal(onlyVersionBump("cargoLock", cargoLock("1.1.0", "1.0.200"), cargoLock("1.2.0-beta.1", "1.0.201")), false, "a dependency bumped in Cargo.lock still needs the macOS tests");
  assert.equal(onlyVersionBump("cargoLock", cargoLock("1.1.0", "1.0.200").replaceAll("\n", "\r\n"), cargoLock("1.2.0-beta.1", "1.0.200").replaceAll("\n", "\r\n")), true);
  assert.equal(onlyVersionBump("package", packageJson("1.1.0"), packageJson("1.2.0-beta.1", "\"x\": \"y\"")), false);
  assert.equal(onlyVersionBump("cargo", "", cargoToml("1.2.0-beta.1")), false, "a version file missing on main is not a bump");
});

test("a release PR skips rust-macos only when its batch is the version bump plus docs, the settings indices and the snapshot", () => {
  const bumps = () => true;
  assert.equal(skipsRustMacos(releaseOnly, bumps), true);
  assert.equal(skipsRustMacos(["docs/architecture/overview.md"], bumps), true);
  assert.equal(skipsRustMacos([...releaseOnly, "src/desktop/tauri/src/lib.rs"], bumps), false);
  assert.equal(skipsRustMacos([...releaseOnly, "src/desktop/tauri/src/macos/AGENTS.md"], bumps), false, "only docs/ is free, not Markdown anywhere");
  assert.equal(skipsRustMacos([...releaseOnly, "src/desktop/ui/main.tsx"], bumps), false);
  assert.equal(skipsRustMacos(releaseOnly, (kind) => kind !== "cargoLock"), false, "Cargo.lock changing more than the fuyu version keeps rust-macos");
  assert.equal(skipsRustMacos([], bumps), false);
});

test("the bump check is asked about each version file by its kind", () => {
  const asked = [];
  skipsRustMacos(releaseOnly, (kind, file) => asked.push([kind, file]) > 0);
  assert.deepEqual(asked, [
    ["package", "package.json"],
    ["tauri", "src/desktop/tauri/tauri.conf.json"],
    ["cargo", "src/desktop/tauri/Cargo.toml"],
    ["cargoLock", "src/desktop/tauri/Cargo.lock"],
  ]);
});
