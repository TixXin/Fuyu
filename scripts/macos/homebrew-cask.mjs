import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const DEFAULT_REPO = "TixXin/fuyu";
export const DEFAULT_CASK_PATH = "scripts/macos/homebrew/fuyu.rb";

const VERSION_PATTERN = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const SHA256_PATTERN = /^[0-9a-f]{64}$/;
const REPO_PATTERN = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;

export function normalizeVersion(raw, { allowPrerelease = false } = {}) {
  const cleaned = String(raw ?? "").trim().replace(/^v/i, "");
  if (!VERSION_PATTERN.test(cleaned)) {
    throw new Error(`Invalid version: "${raw}"`);
  }
  if (!allowPrerelease && cleaned.includes("-")) {
    throw new Error(`Refusing prerelease version "${cleaned}" for stable cask (pass --allow-prerelease to override)`);
  }
  return cleaned;
}

export function normalizeSha256(raw) {
  const cleaned = String(raw ?? "").trim().replace(/^sha256:/i, "").toLowerCase();
  if (!SHA256_PATTERN.test(cleaned)) {
    throw new Error(`Invalid SHA-256 digest: "${raw}"`);
  }
  return cleaned;
}

export function normalizeRepo(raw) {
  const cleaned = String(raw ?? DEFAULT_REPO).trim();
  if (!REPO_PATTERN.test(cleaned)) {
    throw new Error(`Invalid GitHub repository: "${raw}"`);
  }
  return cleaned;
}

export function dmgAssetName(version) {
  return `Fuyu_${version}_aarch64.dmg`;
}

export function dmgDownloadUrl(version, repo = DEFAULT_REPO) {
  const validRepo = normalizeRepo(repo);
  return `https://github.com/${validRepo}/releases/download/v${version}/${dmgAssetName(version)}`;
}

export function sha256File(filePath) {
  return createHash("sha256").update(readFileSync(filePath)).digest("hex");
}

export function parseSha256Sums(text, fileName) {
  const lines = String(text ?? "").replace(/\r\n/g, "\n").split("\n");
  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const match = /^([0-9a-fA-F]{64})\s+\*?(.+)$/.exec(trimmed);
    if (!match) continue;
    const candidate = path.posix.basename(match[2].trim().replaceAll("\\", "/"));
    if (candidate === fileName) {
      return normalizeSha256(match[1]);
    }
  }
  throw new Error(`SHA256SUMS does not contain an entry for ${fileName}`);
}

export function extractVersionFromLatestJson(latestJson, { allowPrerelease = false } = {}) {
  if (!latestJson || typeof latestJson !== "object") {
    throw new Error("latest.json must be a JSON object");
  }
  const version = normalizeVersion(latestJson.version, { allowPrerelease });
  const platforms = latestJson.platforms;
  const hasMac = Boolean(
    platforms &&
    typeof platforms === "object" &&
    (platforms["darwin-aarch64"]?.url || platforms["darwin-aarch64-app"]?.url),
  );
  if (!hasMac) {
    throw new Error(`latest.json for ${version} does not include darwin-aarch64 macOS artifacts`);
  }
  return version;
}

export function extractFromReleaseJson(releaseJson, { allowPrerelease = false } = {}) {
  if (!releaseJson || typeof releaseJson !== "object") {
    throw new Error("Release metadata must be a JSON object");
  }
  const rawTag = releaseJson.tagName ?? releaseJson.tag_name ?? releaseJson.name;
  const version = normalizeVersion(rawTag, { allowPrerelease });
  const assetName = dmgAssetName(version);
  const assets = Array.isArray(releaseJson.assets) ? releaseJson.assets : [];
  const dmgAsset = assets.find((asset) => asset?.name === assetName);
  if (!dmgAsset) {
    throw new Error(`Release v${version} does not contain ${assetName}`);
  }
  const sha256 = dmgAsset.digest ? normalizeSha256(dmgAsset.digest) : null;
  return {
    version,
    assetName,
    assetUrl: dmgAsset.url ?? dmgAsset.browser_download_url ?? null,
    sha256,
  };
}

export function renderCask({ version, sha256, repo = DEFAULT_REPO, allowPrerelease = false }) {
  const validVersion = normalizeVersion(version, { allowPrerelease });
  const validSha256 = normalizeSha256(sha256);
  const validRepo = normalizeRepo(repo);
  const lines = [
    'cask "fuyu" do',
    `  version "${validVersion}"`,
    `  sha256 "${validSha256}"`,
    "",
    `  url "https://github.com/${validRepo}/releases/download/v#{version}/Fuyu_#{version}_aarch64.dmg",`,
    `      verified: "github.com/${validRepo}/"`,
    '  name "Fuyu"',
    '  desc "Floating desktop island for tasks, clipboard, messages, music and AI agents"',
    '  homepage "https://fuyu.tix.xin/"',
    "",
    "  livecheck do",
    "    url :url",
    "    strategy :github_latest",
    "  end",
    "",
    "  auto_updates true",
    "  depends_on arch: :arm64",
    "  depends_on macos: :sequoia",
    "",
    '  app "Fuyu.app"',
    "",
    '  uninstall quit: "com.tixxin.fuyu"',
    "",
    "  zap trash: [",
    '    "~/.fuyu",',
    '    "~/Library/Application Support/com.tixxin.fuyu",',
    '    "~/Library/Caches/com.tixxin.fuyu",',
    '    "~/Library/Preferences/com.tixxin.fuyu.plist",',
    '    "~/Library/Saved Application State/com.tixxin.fuyu.savedState",',
    '    "~/Library/WebKit/com.tixxin.fuyu",',
    "  ]",
    "end",
  ];
  return `${lines.join("\n")}\n`;
}

function assertConsistent(label, entries) {
  const unique = [...new Set(entries.map((entry) => entry.value))];
  if (unique.length > 1) {
    const detail = entries.map((entry) => `${entry.source}=${entry.value}`).join(", ");
    throw new Error(`Conflicting ${label} values: ${detail}`);
  }
  return unique[0] ?? null;
}

export function resolveCaskMetadata(options = {}) {
  const allowPrerelease = Boolean(options.allowPrerelease);
  const repo = normalizeRepo(options.repo ?? DEFAULT_REPO);
  const versions = [];
  const digests = [];

  if (options.version) {
    versions.push({ source: "--version", value: normalizeVersion(options.version, { allowPrerelease }) });
  }
  if (options.latestJsonPath) {
    const latestJson = JSON.parse(readFileSync(options.latestJsonPath, "utf8"));
    versions.push({ source: "--latest-json", value: extractVersionFromLatestJson(latestJson, { allowPrerelease }) });
  }
  if (options.releaseJsonPath || options.releaseJson) {
    const releaseJson = options.releaseJson ?? JSON.parse(readFileSync(options.releaseJsonPath, "utf8"));
    const extracted = extractFromReleaseJson(releaseJson, { allowPrerelease });
    versions.push({ source: "release", value: extracted.version });
    if (extracted.sha256) {
      digests.push({ source: "release-asset-digest", value: extracted.sha256 });
    }
  }

  const version = assertConsistent("version", versions);
  if (!version) {
    throw new Error("Version is required: pass --version, --latest-json, --release-json, or --from-release");
  }
  const assetName = dmgAssetName(version);

  if (options.sha256) {
    digests.push({ source: "--sha256", value: normalizeSha256(options.sha256) });
  }
  if (options.dmgPath) {
    digests.push({ source: "--dmg", value: sha256File(options.dmgPath) });
  }
  if (options.sha256SumsPath || options.sha256SumsText) {
    const sumsText = options.sha256SumsText ?? readFileSync(options.sha256SumsPath, "utf8");
    digests.push({ source: "SHA256SUMS", value: parseSha256Sums(sumsText, assetName) });
  }

  const sha256 = assertConsistent("SHA-256", digests);
  if (!sha256) {
    throw new Error(`SHA-256 for ${assetName} is required: pass --dmg, --sha256sums, --sha256, or release JSON with digest`);
  }

  return {
    version,
    sha256,
    repo,
    assetName,
    url: dmgDownloadUrl(version, repo),
  };
}

function runGh(args) {
  const result = spawnSync("gh", args, { encoding: "utf8", shell: process.platform === "win32" });
  if (result.status !== 0) {
    throw new Error(`gh ${args.join(" ")} failed: ${(result.stderr || result.stdout || "").trim()}`);
  }
  return result.stdout;
}

export function fetchReleaseInputs(tag, repo = DEFAULT_REPO) {
  const validRepo = normalizeRepo(repo);
  const raw = runGh(["release", "view", tag, "--repo", validRepo, "--json", "tagName,assets"]);
  const releaseJson = JSON.parse(raw);
  const assets = Array.isArray(releaseJson.assets) ? releaseJson.assets : [];
  const hasSums = assets.some((asset) => asset?.name === "SHA256SUMS.txt");
  const sha256SumsText = hasSums
    ? runGh(["release", "download", tag, "--repo", validRepo, "-p", "SHA256SUMS.txt", "-O", "-"])
    : null;
  return { releaseJson, sha256SumsText };
}

export function parseArgs(argv) {
  const options = {
    repo: DEFAULT_REPO,
    out: DEFAULT_CASK_PATH,
    stdout: false,
    check: false,
    allowPrerelease: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--stdout") options.stdout = true;
    else if (arg === "--check") options.check = true;
    else if (arg === "--allow-prerelease") options.allowPrerelease = true;
    else if (arg === "--version") options.version = argv[(i += 1)];
    else if (arg === "--sha256") options.sha256 = argv[(i += 1)];
    else if (arg === "--latest-json") options.latestJsonPath = argv[(i += 1)];
    else if (arg === "--release-json") options.releaseJsonPath = argv[(i += 1)];
    else if (arg === "--from-release") options.fromRelease = argv[(i += 1)];
    else if (arg === "--dmg") options.dmgPath = argv[(i += 1)];
    else if (arg === "--sha256sums") options.sha256SumsPath = argv[(i += 1)];
    else if (arg === "--repo") options.repo = argv[(i += 1)];
    else if (arg === "--out") options.out = argv[(i += 1)];
    else throw new Error(`Unknown option: ${arg}`);
  }
  return options;
}

export function runCli(argv, deps = {}) {
  const options = parseArgs(argv);
  const fetch = deps.fetchReleaseInputs ?? fetchReleaseInputs;
  let releaseJson = null;
  let sha256SumsText = null;
  if (options.fromRelease) {
    const fetched = fetch(options.fromRelease, options.repo);
    releaseJson = fetched.releaseJson;
    sha256SumsText = fetched.sha256SumsText;
  }
  const metadata = resolveCaskMetadata({
    ...options,
    releaseJson,
    sha256SumsText,
  });
  const content = renderCask({ ...metadata, allowPrerelease: options.allowPrerelease });

  if (options.check) {
    if (!existsSync(options.out)) {
      throw new Error(`Cask file does not exist: ${options.out}`);
    }
    const current = readFileSync(options.out, "utf8").replace(/\r\n/g, "\n");
    if (current !== content) {
      throw new Error(`Cask file ${options.out} is out of date for v${metadata.version}`);
    }
    return { metadata, content, mode: "check" };
  }

  if (options.stdout) {
    return { metadata, content, mode: "stdout" };
  }

  mkdirSync(path.dirname(path.resolve(options.out)), { recursive: true });
  writeFileSync(options.out, content, "utf8");
  return { metadata, content, mode: "write", out: options.out };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const result = runCli(process.argv.slice(2));
    if (result.mode === "stdout") {
      process.stdout.write(result.content);
    } else if (result.mode === "check") {
      console.log(`[homebrew-cask] up to date: v${result.metadata.version} (${result.metadata.sha256})`);
    } else {
      console.log(`[homebrew-cask] wrote ${result.out} for v${result.metadata.version} (${result.metadata.sha256})`);
    }
  } catch (error) {
    console.error(`[homebrew-cask] ${error.message}`);
    process.exit(1);
  }
}
