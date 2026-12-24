import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { filesInCommit } from "./syncGuard.mjs";

const LIST_DIR = "docs/architecture/rust-rewrite";
const LISTS = ["shell", "productivity", "agents-and-messages", "capture-ai-media", "data-and-contracts"].map((name) => `${LIST_DIR}/${name}.md`);
const PLUGIN_LISTS = `${LIST_DIR}/checklists/`;
const OLD_PRODUCT = ["src/desktop/", "plugins/v3/official/"];
const OLD_TEST = /(^|\/)(tests?|fixtures)\/|(^|\/|_)tests\.rs$|\.test\.[cm]?[jt]sx?$|\.md$/;
const FIX = /^(fixup! |squash! )?fix(\([^)]*\))?!?:/i;
const NOTE = /清单不用改[:：][ \t]*\S/;

export const isOldProduct = (file) => OLD_PRODUCT.some((prefix) => file.startsWith(prefix)) && !OLD_TEST.test(file);

export const isBehaviourList = (file) =>
  LISTS.includes(file) || (file.startsWith(PLUGIN_LISTS) && file.endsWith(".md")) || /^src\/fuyu\/(.+\/)?CHECKLIST\.md$/.test(file);

export function checklistBlock(message, files) {
  const lines = message.split(/\r?\n/).filter((line) => !line.startsWith("#"));
  const subject = lines.find((line) => line.trim()) ?? "";
  if (!FIX.test(subject.trim())) return null;
  if (!files.some(isOldProduct) || files.some(isBehaviourList) || NOTE.test(lines.join("\n"))) return null;
  return [
    "commit-msg: 这是旧版产品代码的修复，新版要照着行为清单重写，漏记就会把这个错带过去。",
    "  二选一：这次一起改行为清单（docs/architecture/rust-rewrite/ 里那五份或 checklists/ 下的单份，或 src/fuyu/ 下的 CHECKLIST.md）；",
    "  或者在提交说明里单独写一行「清单不用改：<原因>」。",
  ].join("\n");
}

function main(messageFile) {
  const root = process.cwd();
  if (!existsSync(path.join(root, LIST_DIR))) return 0;
  const block = checklistBlock(readFileSync(messageFile, "utf8"), filesInCommit(root));
  if (!block) return 0;
  console.error(block);
  return 1;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv[2]));
}
