#!/usr/bin/env node
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { renderCard } from "./card.mjs";
import { gitIn, readFacts, readNewCommits } from "./facts.mjs";
import { findPrivate, visibleText } from "./guard.mjs";
import { FIRST_COMMIT } from "./names.mjs";
import { install, inWindow, TASK, uninstall } from "./schedule.mjs";
import { screenshot } from "./screenshot.mjs";
import { beijingClock, beijingDate, buildStory, caption } from "./story.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const OUT = path.join(ROOT, "node_modules", ".cache", "fuyu-progress", "daily");

const HELP = [
  "用法：node scripts/progress/daily/daily.mjs [--sample] [--force] | --install | --uninstall",
  "",
  "生成 Rust 重构的当天日报：node_modules/.cache/fuyu-progress/daily/<北京日期>/ 下的 progress.png、caption.txt、meta.json。",
  "  --sample      试做的一份，不当成下一份的对比起点",
  "  --force       当天已有也重做",
  `  --scheduled   给计划任务用：只在北京时间 19:30 到 20:00 之间做`,
  `  --install     注册计划任务 ${TASK}（--uninstall 删掉）`,
].join("\n");

const FLAGS = ["--sample", "--force", "--scheduled", "--install", "--uninstall", "--help"];

export function previousCommit(dir, date) {
  const dates = existsSync(dir) ? readdirSync(dir).filter((name) => /^\d{8}$/.test(name) && name < date).sort().reverse() : [];
  for (const name of dates) {
    const file = path.join(dir, name, "meta.json");
    if (!existsSync(file)) continue;
    const meta = JSON.parse(readFileSync(file, "utf8"));
    if (!meta.sample) return meta.commit;
  }
  return FIRST_COMMIT;
}

export function makeDaily({ git, dir, at, sample = false, shoot = screenshot }) {
  const date = beijingDate(at);
  const from = previousCommit(dir, date);
  const commit = git(["rev-parse", "HEAD"]).toString("utf8").trim();
  const added = readNewCommits(git, from, commit);
  const story = buildStory({ now: readFacts(git, commit), before: readFacts(git, from), added, date });
  const html = renderCard(story, at);
  const text = caption(story);
  const found = findPrivate(`${visibleText(html)} ${text}`);
  if (found.length) throw new Error(`图或配文里有不能公开的词：${found.join("、")}`);
  const work = path.join(dir, `.tmp-${date}-${process.pid}`);
  mkdirSync(work, { recursive: true });
  try {
    const png = path.join(work, "progress.png");
    shoot(html, png);
    const sha256 = createHash("sha256").update(readFileSync(png)).digest("hex");
    writeFileSync(path.join(work, "caption.txt"), text);
    writeFileSync(path.join(work, "meta.json"), `${JSON.stringify({ date, commit, newCommits: added.length, sha256, generatedAt: new Date(at).toISOString(), previousCommit: from, sample }, null, 2)}\n`);
    const target = path.join(dir, date);
    rmSync(target, { recursive: true, force: true });
    renameSync(work, target);
    rmSync(path.join(dir, "error.txt"), { force: true });
    return { target, text, newCommits: added.length };
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

function main(argv) {
  const unknown = argv.find((arg) => !FLAGS.includes(arg));
  if (unknown) throw new Error(`不认识参数 ${unknown}\n${HELP}`);
  const has = (flag) => argv.includes(flag);
  if (has("--help")) return HELP;
  if (has("--install")) {
    install({ root: ROOT });
    return `注册好了计划任务 ${TASK}`;
  }
  if (has("--uninstall")) {
    uninstall();
    return `删掉了计划任务 ${TASK}`;
  }
  const at = Date.now();
  if (has("--scheduled") && !inWindow(beijingClock(at))) return `北京时间 ${beijingClock(at)}，不在 19:30 到 20:00 之间，跳过`;
  if (!has("--force") && existsSync(path.join(OUT, beijingDate(at), "meta.json"))) return `${beijingDate(at)} 已经有了，跳过`;
  const { target, text, newCommits } = makeDaily({ git: gitIn(ROOT), dir: OUT, at, sample: has("--sample") });
  return `${target}\n新提交 ${newCommits} 个\n${text}`;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  mkdirSync(OUT, { recursive: true });
  const log = (line) => appendFileSync(path.join(OUT, "run.log"), `${new Date().toISOString()} ${line.replaceAll("\n", " | ")}\n`);
  try {
    const done = main(process.argv.slice(2));
    log(done);
    console.log(done);
  } catch (error) {
    log(`失败：${error.message}`);
    writeFileSync(path.join(OUT, "error.txt"), `${beijingDate(Date.now())} ${error.message}\n`);
    console.error(error.message);
    process.exitCode = 1;
  }
}
