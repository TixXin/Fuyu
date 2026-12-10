import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { pathToFileURL } from "node:url";
import { windowsFiles } from "./windows-build.mjs";

const RELEASE_TAG_PATTERN = /^v(\d+\.\d+\.\d+(?:-(?:alpha|beta|rc)\.\d+)?)$/;

export function parseReleaseTag(tag) {
  const value = typeof tag === "string" ? tag.trim() : "";
  const match = RELEASE_TAG_PATTERN.exec(value);
  if (!match) {
    throw new Error(`Invalid release tag "${value}". Expected format vX.Y.Z or vX.Y.Z-beta.N.`);
  }
  return { tag: value, version: match[1] };
}

export function validateReleaseConfig(tag, config) {
  const parsed = parseReleaseTag(tag);
  const configVersion = typeof config?.version === "string" ? config.version.trim() : "";
  if (configVersion !== parsed.version) {
    throw new Error(`Tag ${parsed.tag} expects version ${parsed.version}, but tauri.conf.json has ${configVersion || "(empty)"}.`);
  }
  const pubkey = typeof config?.plugins?.updater?.pubkey === "string" ? config.plugins.updater.pubkey.trim() : "";
  if (!pubkey) {
    throw new Error("src/desktop/tauri/tauri.conf.json is missing plugins.updater.pubkey.");
  }
  return parsed;
}

function walkFiles(dir) {
  if (!existsSync(dir)) return [];
  const entries = readdirSync(dir, { withFileTypes: true });
  const files = [];
  for (const entry of entries) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      files.push(...walkFiles(full));
    } else if (entry.isFile()) {
      files.push(full);
    }
  }
  return files;
}

export function sha256File(filePath) {
  const hash = createHash("sha256");
  hash.update(readFileSync(filePath));
  return hash.digest("hex");
}

export function verifyDryRunArtifacts(outDir, version) {
  const allFiles = walkFiles(outDir);
  const straySigs = allFiles.filter((file) => file.toLowerCase().endsWith(".sig"));
  if (straySigs.length > 0) {
    const names = straySigs.map((file) => relative(outDir, file).replaceAll("\\", "/")).join(", ");
    throw new Error(`Unsigned dry-run directory must not contain updater .sig files: ${names}`);
  }
  const expected = windowsFiles(outDir, version);
  const required = [
    ["fuyu.exe", expected.exe],
    ["NSIS installer", expected.installer],
    ["MSI installer", expected.msi],
    ["portable archive", expected.portable],
  ];
  const verified = [];
  for (const [label, filePath] of required) {
    if (!filePath || !existsSync(filePath)) {
      throw new Error(`Missing required dry-run artifact (${label}): ${filePath ?? "(not found)"}`);
    }
    const size = statSync(filePath).size;
    if (size <= 0) {
      throw new Error(`Dry-run artifact (${label}) is empty: ${filePath}`);
    }
    verified.push({
      label,
      path: filePath,
      relativePath: relative(outDir, filePath).replaceAll("\\", "/"),
      size,
      sha256: sha256File(filePath),
    });
  }
  const sums = `${verified.map((item) => `${item.sha256}  ${item.relativePath}`).join("\n")}\n`;
  const sumsPath = join(outDir, "SHA256SUMS.txt");
  writeFileSync(sumsPath, sums, "utf8");
  return { verified, sumsPath };
}

function main(argv) {
  const [command, ...rest] = argv;
  if (command === "validate-tag") {
    const [tag, configPath = "src/desktop/tauri/tauri.conf.json"] = rest;
    const config = JSON.parse(readFileSync(configPath, "utf8"));
    const { version } = validateReleaseConfig(tag, config);
    if (process.env.GITHUB_OUTPUT) {
      writeFileSync(process.env.GITHUB_OUTPUT, `version=${version}\n`, { flag: "a", encoding: "utf8" });
    }
    console.log(version);
    return;
  }
  if (command === "verify") {
    const [outDir, version] = rest;
    if (!outDir || !version) {
      throw new Error("usage: node scripts/release/dry-run-check.mjs verify <out-dir> <version>");
    }
    const { verified, sumsPath } = verifyDryRunArtifacts(outDir, version);
    for (const item of verified) {
      console.log(`${item.sha256}  ${item.relativePath} (${item.size} bytes)`);
    }
    console.log(`Wrote ${sumsPath}`);
    return;
  }
  throw new Error("usage: node scripts/release/dry-run-check.mjs validate-tag <tag> [config] | verify <out-dir> <version>");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
