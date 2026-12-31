import { compareVersions, isPrerelease } from "./channel.mjs";
import { isVersion } from "./versions.mjs";

export const DRAFT_MARKER = "<!-- release-notes-draft -->";

const INTERNAL_SCOPES = new Set(["tooling", "release", "tasks", "docs", "ci"]);
const ZH_ORDINALS = ["一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];
const MAC_GUIDE = "https://github.com/TixXin/fuyu/blob/main/docs/features/macos-install.md";
const PLATFORM_SCOPES = { macos: "Mac", mac: "Mac", windows: "Windows", win32: "Windows" };
const EN_ORDINALS = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
const MERGED_HINT = `
The changes below are the betas' notes, newest beta first: merge duplicates, keep what
changed later, put the most important first. The commits listed came after the last beta.`;
const DOWNLOADS ="https://github.com/TixXin/fuyu/releases/download";
const MIRROR = "https://gh-proxy.org/";
const MS_STORE = "https://apps.microsoft.com/detail/9NBVDB94KX37";

export function downloadLinks(version, { mac: withMac = true } = {}) {
  const base = `${DOWNLOADS}/v${version}`;
  const windows = `${base}/Fuyu_${version}_x64-setup.exe`;
  const portable = `${base}/Fuyu_${version}_x64-portable.zip`;
  const mac = `${base}/Fuyu_${version}_aarch64.dmg`;
  const store = isPrerelease(version) ? "" : ` · [Microsoft Store](${MS_STORE})`;
  return {
    zh: `**下载**：[Windows](${windows})${store} · [Windows 便携版](${portable})${withMac ? ` · [Mac（Apple 芯片）](${mac})` : ""}　国内镜像：[Windows](${MIRROR}${windows}) · [便携版](${MIRROR}${portable})${withMac ? ` · [Mac](${MIRROR}${mac})` : ""}`,
    en: `**Download**: [Windows](${windows})${store} · [Windows portable](${portable})${withMac ? ` · [Mac (Apple silicon)](${mac})` : ""}`,
  };
}

export function intelNotes(text, version) {
  const intel = `${DOWNLOADS}/v${version}/Fuyu_${version}_x64.dmg`;
  if (text.includes(intel)) return text;
  const mac = `${DOWNLOADS}/v${version}/Fuyu_${version}_aarch64.dmg`;
  const item = `- \`Fuyu_${version}_aarch64.dmg\`:`;
  return text
    .replace(`[Mac（Apple 芯片）](${mac})`, (link) => `${link} · [Mac（Intel，实验版）](${intel})`)
    .replace(`[Mac](${MIRROR}${mac})`, (link) => `${link} · [Mac（Intel，实验版）](${MIRROR}${intel})`)
    .replace(`[Mac (Apple silicon)](${mac})`, (link) => `${link} · [Mac (Intel, experimental)](${intel})`)
    .split("\n")
    .flatMap((line) => (line.startsWith(item) ? [line, `- \`Fuyu_${version}_x64.dmg\`: experimental macOS installer for Intel Macs, macOS 15 or later; not tested on Intel hardware.`] : [line]))
    .join("\n");
}

export function baseTag(version, tags) {
  const earlier = tags
    .filter((tag) => isVersion(tag.replace(/^v/, "")))
    .filter((tag) => compareVersions(tag.replace(/^v/, ""), version) < 0)
    .filter((tag) => isPrerelease(version) || !isPrerelease(tag.replace(/^v/, "")))
    .sort((left, right) => compareVersions(left.replace(/^v/, ""), right.replace(/^v/, "")));
  return earlier.at(-1) ?? null;
}

export function userFacingCommits(commits) {
  return commits.filter(({ subject }) => {
    const match = /^(feat|fix|perf)(?:\(([^)]+)\))?!?:/.exec(subject);
    return match && !INTERNAL_SCOPES.has(match[2] ?? "");
  });
}

export function commitPlatform(subject) {
  const scope = /^\w+\(([^)]+)\)/.exec(subject)?.[1] ?? "";
  return PLATFORM_SCOPES[scope] ?? null;
}

const NEW_APP_SUBJECT = /^[a-z]+\((next|rewrite|rust-rewrite)(\/[^)]*)?\)!?:/;

export const isNewAppCommit = ({ subject }) => NEW_APP_SUBJECT.test(subject);

const NOTE_LINE = /^Release note( \(en\))?:\s*(.+)$/;
const CHECK_LINE = /^Manual check:\s*(.+)$/;

export function commitNotes(commits) {
  const zh = [];
  const en = [];
  const checks = [];
  for (const { hash, body = "" } of commits) {
    for (const raw of body.split("\n")) {
      const line = raw.trim();
      const note = NOTE_LINE.exec(line);
      if (note) (note[1] ? en : zh).push(note[2].trim());
      const check = CHECK_LINE.exec(line);
      if (check) checks.push(`${hash} ${check[1].trim()}`);
    }
  }
  return { zh, en, checks };
}

const bullets = (lines) => lines.map((line) => `- ${line}`).join("\n");

function betaNumber(version) {
  const number = Number(/-beta\.(\d+)$/.exec(version)?.[1]);
  return Number.isInteger(number) && number > 0 ? number : null;
}

export function draftNotes(version, base, commits, merged = null, since = base) {
  const core = version.replace(/-.*/, "");
  const beta = isPrerelease(version);
  const number = betaNumber(version);
  const zhWhich = number && number <= 10 ? `第${ZH_ORDINALS[number - 1]}个测试版` : "测试版";
  const enWhich = number && number <= 10 ? `the ${EN_ORDINALS[number - 1]} beta` : "a beta";
  const zhInstall = `已经装了浮屿的，在 设置 → 关于 里更新就行；手动安装时 Windows 直接覆盖安装，Mac 把新的 Fuyu 拖进「应用程序」替换旧的。待办、笔记、设置和已连接的邮箱都会保留。Mac 版已通过苹果公证，第一次打开时系统问「确定要打开吗」，点「打开」即可；从 0.3.17 或更早的版本更新上来，要在系统设置里重新勾一次「辅助功能」「屏幕录制」和「自动化」，步骤见[在 Mac 上安装浮屿](${MAC_GUIDE})。`;
  const enInstall = `If Fuyu is installed, update it from Settings → About. To install by hand, run the Windows installer over your current version, or drag the new Fuyu into Applications on a Mac to replace the old one. Todos, notes, settings and connected mailboxes are kept. The Mac app is notarized by Apple: the first time, macOS asks whether to open it, click Open. Updating from 0.3.17 or earlier, turn Accessibility, Screen Recording and Automation on again in System Settings ([steps, in Chinese](${MAC_GUIDE})).`;
  const zhAbout = beta
    ? `这是 ${core} 的${zhWhich}，只推送给在 设置 → 关于 → 版本 里选择了「测试版」通道的用户，以及到 Release 页面手动下载安装的用户；稳定版用户不会收到。选测试版的用户正式版本发布时也照常收到；切回稳定版不会降级。${zhInstall}`
    : `${version} 正式版${base ? `，包含 ${base} 以来的全部改动` : ""}。${zhInstall}也可从 [Microsoft Store](${MS_STORE}) 安装（微软签名、随商店自动更新、不弹 SmartScreen）；直接下载的安装包没有代码签名，Windows SmartScreen 提示"未知发布者"时，点「更多信息 → 仍要运行」。`;
  const enAbout = beta
    ? `This is ${enWhich} of ${core}. It reaches only users who chose the Beta channel under Settings → About → Version, or who install it by hand from the Releases page; users on the stable channel are not offered it. Beta users still get every final release, and switching back to Stable never downgrades. ${enInstall}`
    : `The ${version} release${base ? `, with everything since ${base}` : ""}. ${enInstall} Also available on [Microsoft Store](${MS_STORE}) (signed and updated by the Store, no SmartScreen prompt). The direct Windows installers are not code-signed; if Windows SmartScreen says "Unknown publisher", choose "More info → Run anyway".`;
  const links = downloadLinks(version);
  const listed = userFacingCommits(commits);
  const changes = listed.length > 0 ? listed.map(({ hash, subject }) => `- ${hash} ${commitPlatform(subject) ? `[${commitPlatform(subject)}] ` : ""}${subject}`).join("\n") : "- (no feat/fix/perf commits found)";
  const written = commitNotes(commits);
  const checks = written.checks.length ? `\nManual checks the commits asked for (show them to the user before releasing):\n${bullets(written.checks)}\n` : "";
  const zhChanges = [merged?.zh, bullets(written.zh)].filter(Boolean).join("\n\n") || "-";
  const enChanges = [merged?.en, bullets(written.en)].filter(Boolean).join("\n\n") || "-";
  return `${DRAFT_MARKER}
<!-- Rewrite the commits below into lines for users in both languages, then delete this
comment, the marker above and the commit list. pnpm release refuses to publish while the
marker is here. Commits tagged [Mac] or [Windows] change only that system: start their
lines with （Mac） / （Windows） (English: (Mac) / (Windows)), see docs/releases/README.md.${merged ? MERGED_HINT : ""}
Lines already under 更新内容 / What's New come from the commits' "Release note:" lines:
merge, reorder and fill in the commits that wrote none.
Commits since ${since ?? "the first commit"}: -->
<!--
${changes}
${checks}-->

## 关于这个版本

${links.zh}

${zhAbout}

## 更新内容

${zhChanges}

---

## About this release

${links.en}

${enAbout}

## What's New

${enChanges}

## Downloads

- \`Fuyu_${version}_x64-setup.exe\`: Windows x64 EXE installer.${beta ? "" : `\n- [Microsoft Store](${MS_STORE}): Windows x64 signed MSIX package, updated automatically by the Store.`}
- \`*.msi\`: Windows x64 MSI installer${beta ? " (its internal MSI version is numeric, because MSI versions must be)" : ""}.
- \`Fuyu_${version}_x64-portable.zip\`: Windows x64 portable version: unzip it anywhere you can write to (another drive, a USB stick) and run \`fuyu.exe\`; data stays in the \`data\` folder next to it, and it does not update itself.
- \`Fuyu_${version}_aarch64.dmg\`: macOS installer for Apple silicon, macOS 15 or later.
- \`SHA256SUMS.txt\`: SHA-256 checksums for the installers and the portable zip.
`;
}
