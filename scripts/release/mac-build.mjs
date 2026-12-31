import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { gunzipSync } from "node:zlib";
import { prepareReleaseResources, releaseResources, verifyShippedResources } from "../plugins-v3/release-resources.mjs";
import { buildCli, verifyMacCli, withCli } from "../fuyu-cli/bundle.mjs";
import { runShortage, runStarved } from "../mq/runnerShortage.mjs";
import { ciRunTitle } from "./ci-artifact.mjs";
import { downloadCiBuild, signUpdate, startCiBuild } from "./ci-build.mjs";
import { releaseClock } from "./timing.mjs";

export { signerArgs } from "./ci-build.mjs";

export const MAC_WORKFLOW = "release-macos.yml";

export function macArtifact(version, arch = "aarch64") {
  return `fuyu-macos-${arch === "x64" ? "x64-" : ""}${version}`;
}

export function macOverlay() {
  return {
    bundle: withCli({ createUpdaterArtifacts: false, resources: releaseResources() }, "darwin"),
  };
}

export function verifyMacResources(appDir) {
  verifyShippedResources(join(appDir, "Contents", "Resources"));
  verifyMacCli(appDir);
}

function readTarString(buffer, start, length) {
  const slice = buffer.subarray(start, start + length);
  const end = slice.indexOf(0);
  return (end === -1 ? slice : slice.subarray(0, end)).toString("utf8");
}

function readTarSize(buffer, start) {
  const first = buffer[start];
  if ((first & 0x80) !== 0) {
    let value = first & 0x7f;
    for (let i = 1; i < 12; i += 1) value = value * 256 + buffer[start + i];
    return value;
  }
  const text = readTarString(buffer, start, 12).trim();
  if (!text) return 0;
  if (!/^[0-7]+$/.test(text)) return Number.NaN;
  return Number.parseInt(text, 8);
}

function paxPathFrom(slice) {
  let path = null;
  let pos = 0;
  while (pos < slice.length) {
    const space = slice.indexOf(0x20, pos);
    if (space <= pos) break;
    const length = Number(slice.subarray(pos, space).toString("ascii"));
    if (!Number.isInteger(length) || length <= 0 || pos + length > slice.length) break;
    const record = slice.subarray(space + 1, pos + length - 1).toString("utf8");
    const eq = record.indexOf("=");
    if (eq > 0 && record.slice(0, eq) === "path") path = record.slice(eq + 1);
    pos += length;
  }
  return path;
}

export function macArchiveProblem(archivePath, { appName = "Fuyu.app", binary = "Contents/MacOS/fuyu" } = {}) {
  let data;
  try {
    data = gunzipSync(readFileSync(archivePath));
  } catch (error) {
    return `${archivePath} is not a readable .tar.gz archive: ${error.message}`;
  }
  let offset = 0;
  let nextPaxPath = null;
  let nextLongName = null;
  let hasBinary = false;
  const expectedBinary = `${appName}/${binary}`;
  while (offset + 512 <= data.length) {
    let empty = true;
    for (let i = 0; i < 512; i += 1) {
      if (data[offset + i] !== 0) {
        empty = false;
        break;
      }
    }
    if (empty) break;
    const size = readTarSize(data, offset + 124);
    if (!Number.isFinite(size) || size < 0) return `${archivePath} has a corrupt tar header at byte ${offset}`;
    const typeflag = String.fromCharCode(data[offset + 156]);
    const name = readTarString(data, offset, 100);
    const prefix = readTarString(data, offset + 345, 155);
    const ustarPath = prefix ? `${prefix}/${name}` : name;
    const contentStart = offset + 512;
    const contentEnd = contentStart + size;
    if (contentEnd > data.length) return `${archivePath} is truncated at entry "${ustarPath}"`;
    offset = contentStart + Math.ceil(size / 512) * 512;
    if (typeflag === "x") {
      nextPaxPath = paxPathFrom(data.subarray(contentStart, contentEnd));
      continue;
    }
    if (typeflag === "L") {
      nextLongName = data.subarray(contentStart, contentEnd).toString("utf8").replace(/\0+$/, "");
      continue;
    }
    if (typeflag === "g" || typeflag === "K") continue;
    const rawPath = nextPaxPath ?? nextLongName ?? ustarPath;
    nextPaxPath = null;
    nextLongName = null;
    const normalized = rawPath.replace(/^(?:\.\/)+/, "").replace(/\/+$/, "");
    const segments = normalized.split("/");
    if (!normalized || normalized.startsWith("/") || segments.includes("..")) {
      return `${archivePath} contains an unsafe path "${rawPath}"`;
    }
    if (segments.some((segment) => segment.startsWith("._") || segment === ".DS_Store")) {
      return `${archivePath} contains macOS metadata entry "${rawPath}" (pack with COPYFILE_DISABLE=1)`;
    }
    if (normalized !== appName && !normalized.startsWith(`${appName}/`)) {
      return `${archivePath} contains unexpected top-level entry "${rawPath}" outside ${appName}`;
    }
    if (normalized === expectedBinary) hasBinary = true;
  }
  if (!hasBinary) return `${archivePath} does not hold ${expectedBinary}`;
  return null;
}

export function macFiles(dir, version, arch = "aarch64") {
  const archive = join(dir, `Fuyu_${version}_${arch}.app.tar.gz`);
  return { archive, signature: `${archive}.sig`, dmg: join(dir, `Fuyu_${version}_${arch}.dmg`) };
}

export function startMacBuild(run, { repo, revision, version }) {
  return startCiBuild(run, { workflow: MAC_WORKFLOW, repo, revision, version });
}

const INTEL_RUN_KEPT_MS = 6 * 24 * 60 * 60_000;

export function findIntelRun(run, { repo, revision, version, now = Date.now() }) {
  const listed = run("gh", ["run", "list", "--repo", repo, "--workflow", MAC_WORKFLOW, "--limit", "40", "--json", "databaseId,createdAt,event,displayTitle,status,conclusion"], { capture: true, allowFailure: true });
  if (listed.status !== 0) return null;
  const title = ciRunTitle(MAC_WORKFLOW, version, revision, "x64");
  return JSON.parse(listed.stdout || "[]").find((found) => found.event === "workflow_dispatch" && found.displayTitle === title && now - Date.parse(found.createdAt) < INTEL_RUN_KEPT_MS && (found.status !== "completed" || found.conclusion === "success")) ?? null;
}

export function startIntelBuild(run, { repo, revision, version }) {
  const found = findIntelRun(run, { repo, revision, version });
  if (found) return { runId: found.databaseId };
  return startCiBuild(run, { workflow: MAC_WORKFLOW, repo, revision, version, inputs: { arch: "x64" } });
}

export function finishIntelBuild(run, { repo, version, revision, since, runId, dir, clock = releaseClock, shortage = () => false, wait }) {
  const arch = "x64";
  const problem = downloadCiBuild(run, { workflow: MAC_WORKFLOW, label: "Intel macOS", repo, artifact: macArtifact(version, arch), since, runId, revision, version, arch, dir, clock, shortage, wait });
  if (problem) return problem;
  const files = macFiles(dir, version, arch);
  if (!existsSync(files.archive) || !existsSync(files.dmg)) return `the Intel macOS build has no ${files.archive} or ${files.dmg}`;
  const badArchive = macArchiveProblem(files.archive);
  if (badArchive) return badArchive;
  if (!signUpdate(files.archive, version) || !existsSync(files.signature)) return "could not sign the Intel macOS update package with the updater key";
  clock.done("Intel macOS signing", "The Intel macOS update package is signed for the updater.");
  return null;
}

export function handOver(local, { log = console.log } = {}) {
  const state = { handed: false, explained: false };
  state.shortage = (run, repo, runId) => {
    const why = local?.problem();
    if (!local || why) {
      if (why && !state.explained) log(`  Not building macOS on this machine: ${why}.`);
      state.explained = true;
      return runShortage(run, repo, runId);
    }
    state.handed = runStarved(run, repo, runId);
    return false;
  };
  return state;
}

export function finishMacBuild(run, { repo, version, revision, since, runId, dir, clock = releaseClock, onBuilt = null, local = null, wait }) {
  const fallback = handOver(local);
  const problem = downloadCiBuild(run, { workflow: MAC_WORKFLOW, label: "macOS", repo, artifact: macArtifact(version), since, runId, revision, version, dir, clock, onBuilt, shortage: fallback.shortage, wait });
  if (problem && fallback.handed) {
    console.log(`${clock.stamp()} GitHub had no macOS runner free and cancelled the build; building the Mac version on this machine instead.`);
    return local.build();
  }
  if (problem) return problem;
  const files = macFiles(dir, version);
  if (!existsSync(files.archive) || !existsSync(files.dmg)) return `the macOS build has no ${files.archive} or ${files.dmg}`;
  const badArchive = macArchiveProblem(files.archive);
  if (badArchive) return badArchive;
  if (!signUpdate(files.archive, version) || !existsSync(files.signature)) return "could not sign the macOS update package with the updater key";
  clock.done("macOS signing", "The macOS update package is signed for the updater.");
  return null;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, arg, extra, third] = process.argv.slice(2);
  try {
    if (command === "config") {
      writeFileSync("src/desktop/tauri/tauri.release.conf.json", `${JSON.stringify(macOverlay(), null, 2)}\n`);
      await prepareReleaseResources();
      buildCli({ platform: "darwin" });
    } else if (command === "verify") {
      if (!arg) throw new Error("usage: node scripts/release/mac-build.mjs verify <appDir> [archive]");
      verifyMacResources(arg);
      if (extra) {
        const problem = macArchiveProblem(extra);
        if (problem) throw new Error(problem);
      }
    } else if (command === "verify-archive") {
      if (!arg) throw new Error("usage: node scripts/release/mac-build.mjs verify-archive <archive> [appName] [binary]");
      const options = { ...(extra ? { appName: extra } : {}), ...(third ? { binary: third } : {}) };
      const problem = macArchiveProblem(arg, options);
      if (problem) throw new Error(problem);
    } else {
      throw new Error("usage: node scripts/release/mac-build.mjs config|verify|verify-archive [args]");
    }
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
