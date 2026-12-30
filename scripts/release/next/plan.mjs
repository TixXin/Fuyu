import { compareVersions, isPrerelease, shouldUpdateBetaManifest } from "../channel.mjs";

export const REPO = "TixXin/fuyu";
export const WORKFLOW = "release-next.yml";
export const STABLE_CHANNEL = "next-channel";
export const BETA_CHANNEL = "next-beta-channel";
export const NOT_LATEST = ["--prerelease", "--latest=false"];

export const tagOf = (version) => `next-v${version}`;
export const notesPath = (version) => `docs/releases/next/v${version}.md`;
export const downloadUrl = (tag, name) => `https://github.com/${REPO}/releases/download/${tag}/${name}`;

export function versionIn(cargoToml) {
  const found = /\[workspace\.package\][^[]*?\nversion = "([^"]+)"/.exec(cargoToml);
  if (!found) throw new Error("no version in src/fuyu/app/Cargo.toml");
  return found[1];
}

export function assetNames(version) {
  return {
    setup: `Fuyu_${version}_x64-setup.exe`,
    portable: `Fuyu_${version}_x64-portable.zip`,
    dmg: `Fuyu_${version}_aarch64.dmg`,
    archive: `Fuyu_${version}_aarch64.app.tar.gz`,
  };
}

export function channelsFor(version, published) {
  if (isPrerelease(version)) {
    if (published.beta && compareVersions(version, published.beta) <= 0) throw new Error(`${version} is not newer than ${published.beta} on ${BETA_CHANNEL}`);
    return [BETA_CHANNEL];
  }
  if (published.stable && compareVersions(version, published.stable) <= 0) throw new Error(`${version} is not newer than ${published.stable} on ${STABLE_CHANNEL}`);
  return shouldUpdateBetaManifest(version, published.beta) ? [STABLE_CHANNEL, BETA_CHANNEL] : [STABLE_CHANNEL];
}

export function manifest({ version, notes, signatures, date }) {
  const names = assetNames(version);
  const windows = { signature: signatures.setup, url: downloadUrl(tagOf(version), names.setup) };
  const mac = { signature: signatures.archive, url: downloadUrl(tagOf(version), names.archive) };
  return {
    version,
    notes,
    pub_date: date,
    published_at: date,
    platforms: {
      "windows-x86_64": windows,
      "windows-x86_64-nsis": windows,
      "darwin-aarch64": mac,
      "darwin-aarch64-app": mac,
    },
  };
}
