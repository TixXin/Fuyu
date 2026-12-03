import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { parseRepository } from "@fuyu/plugin-manifest";
import { readManifest } from "./build.mjs";
import { check } from "./check.mjs";
import { git, repoPrefix, resolveCommit } from "./git.mjs";
import { createGitHub } from "./publish/github.mjs";
import { signCommitAt } from "./sign.mjs";

export const MARKET_REPOSITORY = "TixXin/fuyu-plugins";
export const MARKET_BRANCH = "main";

export class PublishError extends Error {}

export function submissionPath(name) {
  const match = /^@([a-z0-9][a-z0-9._-]*)\/([a-z0-9][a-z0-9._-]*)$/.exec(String(name ?? ""));
  if (!match) throw new PublishError(`"${name}" is not a scoped plugin name such as @someone/clock`);
  return `plugins/v3/${match[1]}/${match[2]}.json`;
}

export function mergeSubmission(existing, signed, path) {
  const row = { version: signed.version, repository: signed.repository, commit: signed.commit, authorSignature: signed.authorSignature };
  const key = { keyId: signed.authorSignature.keyId, publicKey: signed.publicKey };
  const notes = [];
  if (!existing) {
    return { file: { name: signed.name, ...(path ? { path } : {}), authorKeys: [key], versions: [row] }, first: true, notes };
  }
  if (existing.name !== signed.name) throw new PublishError(`the market file is for ${existing.name}, not ${signed.name}`);
  if ((existing.path ?? "") !== path) throw new PublishError(`the market file says the plugin is in "${existing.path ?? ""}" of its repository and it is now in "${path}"; moving it is a change for the maintainers, ask in a pull request`);
  const versions = Array.isArray(existing.versions) ? existing.versions : [];
  if (versions.some((entry) => entry.version === signed.version)) throw new PublishError(`version ${signed.version} is already in the market file; a listed version cannot be replaced, raise the version`);
  const keys = Array.isArray(existing.authorKeys) ? existing.authorKeys : [];
  const known = keys.some((entry) => entry.keyId === key.keyId);
  if (!known) notes.push(`your signing key ${key.keyId} is new to this plugin: the market treats a new key like a new author and users confirm the update again`);
  return { file: { ...existing, authorKeys: known ? keys : [...keys, key], versions: [...versions, row] }, first: false, notes };
}

export const submissionText = (file) => `${JSON.stringify(file, null, 2)}\n`;

function plainName(app, locale) {
  const name = app?.displayName;
  return typeof name === "string" ? name : (name?.[locale] ?? name?.en ?? name?.["zh-CN"] ?? "");
}

export function pullRequest({ signed, path, first, pkg, appKey = "fuyu", checked }) {
  const zh = plainName(pkg[appKey], "zh-CN") || signed.name;
  const en = plainName(pkg[appKey], "en") || signed.name;
  const title = first ? `上架 ${zh} ${signed.version} / List ${en} ${signed.version}` : `更新 ${zh} 到 ${signed.version} / Update ${en} to ${signed.version}`;
  const lines = [
    `## ${first ? "上架" : "更新"} ${signed.name} ${signed.version}`,
    "",
    `- 插件 / Plugin: \`${signed.name}\``,
    `- 源码 / Source: ${signed.repository}`,
    `- 提交 / Commit: \`${signed.commit}\``,
    ...(path ? [`- 插件目录 / Folder: \`${path}\``] : []),
    "",
    `\`fuyu-plugin check --market\`: ${checked ? `${checked.errors.length} error(s), ${checked.warnings.length} warning(s)` : "skipped"}.`,
    "",
    "由 `fuyu-plugin publish` 生成。/ Opened by `fuyu-plugin publish`.",
  ];
  return { title, body: `${lines.join("\n")}\n` };
}

function slug(name, version) {
  return `publish/${name.replace(/^@/, "").replace(/[^A-Za-z0-9._-]+/g, "-")}-${version}`;
}

function dirtyFiles(dir) {
  return git(dir, ["status", "--porcelain", "--untracked-files=no", "--", "."]).toString("utf8").split("\n").filter(Boolean);
}

export async function publish(dir, options = {}) {
  const root = resolve(dir);
  const appKey = options.appKey ?? "fuyu";
  const market = options.market ?? MARKET_REPOSITORY;
  const github = options.github ?? createGitHub();
  const log = options.log ?? (() => {});
  const warnings = [];
  if (String(readManifest(root).name ?? "").startsWith("@fuyu/")) throw new PublishError("official @fuyu plugins are listed by the maintainers without author signatures; see 官方插件 in docs/plugins/publish.md");
  const commit = options.commit ?? "HEAD";
  const sha = resolveCommit(root, commit);
  const head = resolveCommit(root, "HEAD");
  const dirty = dirtyFiles(root);
  if (sha === head && dirty.length > 0) throw new PublishError(`the plugin folder has changes that are not committed (${dirty.length} file(s)); the market builds the commit, so commit them first or pass --commit`);
  let checked = null;
  if (options.check !== false) {
    checked = await check(root, { appKey, allowExperimental: false, listing: "warn", official: options.official });
    if (sha !== head) warnings.push({ code: "publish:check-folder", message: `check ran on the folder as it is, which is not ${sha.slice(0, 12)}` });
    if (!checked.ok) return { ok: false, stage: "check", checked, warnings };
  }
  const signed = signCommitAt(root, options.privateKey, { commit: sha });
  const ref = parseRepository(readManifest(root).repository ?? "");
  const repoName = ref ? `${ref.owner}/${ref.repo}` : null;
  const ghReady = github.available();
  if (ghReady && repoName && !github.hasCommit(repoName, sha)) throw new PublishError(`${sha.slice(0, 12)} is not on GitHub in ${repoName}; push it first (git push)`);
  if (!ghReady) {
    const remote = git(root, ["branch", "-r", "--contains", sha]).toString("utf8").trim();
    if (!remote) throw new PublishError(`${sha.slice(0, 12)} is on no remote branch; push it first (git push)`);
    warnings.push({ code: "publish:gh", message: "the GitHub command line (gh) is not installed or not logged in, so the pull request is not opened; the file is written instead" });
  }
  const path = repoPrefix(root).replace(/\/$/, "");
  const target = submissionPath(signed.name);
  const current = ghReady ? github.readFile(market, target, MARKET_BRANCH) : null;
  const merged = mergeSubmission(current ? JSON.parse(current.text) : null, signed, path);
  merged.notes.forEach((message) => warnings.push({ code: "publish:new-key", message }));
  const text = submissionText(merged.file);
  const request = pullRequest({ signed, path, first: merged.first, pkg: readManifest(root), appKey, checked });
  const result = { ok: true, signed, market, target, text, first: merged.first, request, checked, warnings, url: null, file: null };
  if (options.out || !ghReady) {
    result.file = resolve(root, options.out ?? `build/${target.split("/").pop()}`);
    mkdirSync(dirname(result.file), { recursive: true });
    writeFileSync(result.file, text);
  }
  if (options.dryRun || !ghReady || options.out) return result;
  const me = github.login();
  const repo = github.canPush(market) ? market : await github.fork(market);
  const branch = slug(signed.name, signed.version);
  log(`opening ${branch} on ${repo}`);
  github.createBranch(repo, branch, github.branchSha(repo, MARKET_BRANCH));
  const there = github.readFile(repo, target, branch);
  github.putFile(repo, target, { text, branch, sha: there?.sha, message: `${merged.first ? "add" : "update"} ${signed.name} ${signed.version}` });
  result.url = github.openPullRequest(market, { head: `${repo === market ? market.split("/")[0] : me}:${branch}`, base: MARKET_BRANCH, title: request.title, body: request.body });
  return result;
}
