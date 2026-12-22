import path from "node:path";
import { fileURLToPath } from "node:url";
import { autolandCommand } from "./autoland.mjs";
import { bring } from "./bring.mjs";
import { checkCommit } from "./checkCommit.mjs";
import { checkPush } from "./checkPush.mjs";
import { commitPart } from "./commitPart.mjs";
import { land, pendingCommits } from "./land.mjs";
import { followCommand, peerCommand, peerSync } from "./peer.mjs";
import { peerRewrite } from "./peerRewrite.mjs";
import { ONE_EXIT, followsPeer } from "./peerLink.mjs";
import { postmergeCheckCommand } from "./postmergeCheck.mjs";
import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";
import { sync } from "./sync.mjs";
import { tryCi } from "./try.mjs";
import { readRecord, verificationRefusal, verifyCommand } from "./verify.mjs";
import { waitCommand } from "./wait.mjs";

const BATCH_COMMITS = 30;

export function batchAdvice(commits, now = Date.now()) {
  if (!commits.length) return { due: false, reason: "没有没推的提交" };
  if (commits.length >= BATCH_COMMITS) return { due: true, reason: `攒了 ${commits.length} 个提交` };
  const minutes = (now - Math.min(...commits.map((commit) => commit.at))) / 60_000;
  return { due: false, reason: `${commits.length} 个提交没推，最早的 ${Math.max(0, Math.round(minutes))} 分钟前` };
}

function pending() {
  tryGit(["fetch", "origin", INTEGRATION_BRANCH, "--quiet"]);
  const commits = pendingCommits();
  for (const { subject } of commits) console.log(`  ${subject}`);
  const { due, reason } = batchAdvice(commits);
  console.log(due ? `[pending] ${reason}，一批越大推的时候挂了越难对到是哪个提交，请尽快 pnpm mq:verify、pnpm mq:land` : `[pending] ${reason}；会话完成后执行 pnpm mq:verify、pnpm mq:land`);
  return 0;
}

function option(args, name) {
  const at = args.indexOf(name);
  return at >= 0 ? args[at + 1] ?? "" : null;
}

export function listOption(args, name) {
  const at = args.indexOf(name);
  if (at < 0) return null;
  const rest = args.slice(at + 1);
  const end = rest.findIndex((arg) => arg.startsWith("--"));
  return end < 0 ? rest : rest.slice(0, end);
}

const LAND_OPTIONS = ["--yes", "--wait", "--body", "--title", "--only", "--urgent", "--upto", "--keep-open", "--unverified", "--skip-postmerge", "--peer-offline"];

const HELP = [
  "用法：node scripts/mq/mq.mjs <命令> [参数]",
  "",
  "  pending                 列出本地还没推的提交，说到没到该提 PR 的时候",
  "  verify [提交号] [参数]   在验证目录（主工作区旁的 <仓库名>-verify）切到这个提交（默认本地 main），并行跑 pnpm verify、回归页、build:exe，同时把这个提交推到 try/ 分支等 CI（ci），记下结果",
  "      --only <项,…>       只跑 verify、regression、exe、ci 里的几项",
  "      --no-ci             不推 try 分支、不等 CI（没网时）；land 照样要求 ci 过，之后 --only ci 补上",
  "      --pages <词…>       回归页只跑页面名带这些词的，用来重跑挂过的页",
  "      --force             丢掉验证目录里没复制回来的改动",
  "  land --yes [参数]       把本地提交推到 land/ 分支、开 PR 并开启自动合并；不写 --yes 不会推",
  "      --body <文件>       中文 PR 正文",
  "      --title <标题>      英文 PR 标题，默认取第一个提交的标题",
  "      --upto <提交号>     只带本地 main 上到这个提交为止的提交，提交号不变，复用本机固定 land/ 分支更新同一个 PR",
  "      --keep-open <N,…>   这些 issue 不自动加 Closes #N（逗号或空格分隔，可重复）",
  "      --only <提交号…> --urgent   紧急修复：只把这几个提交重新叠到 main 上；提交号会变，本地 main 之后要多合一次",
  "      --unverified        要合入的提交没经 mq:verify 验证完也照样推（只改了文档时不用加）",
  "      --skip-postmerge    跳过推前合入整合检查（postmerge-check）",
  "      --peer-offline      这台平时由另一台机器推 PR；那台长时间不在线时才从这台推",
  "      --wait              在前台等到合入",
  "  postmerge-check [<基准>]  只对 基准..HEAD 改动影响范围跑轻量整合检查（行数/断链/插件/i18n/设置白名单/comctl32）",
  "  wait [PR 号] [--update]  等 PR 合入，把本地 main 跟上；--update 在它落后时更新分支",
  "  sync                    把 origin/main 合进本地 main，配了 fuyu.peer 的再和另一台同步一轮；挡路的没提交文件能三方合并就照样跟上",
  "  peer-rewrite <提交> --yes | --continue | --abort   用户要求改写两台都有的提交时，把两台一起换到改好的提交；不强推，停在哪步会说",
  "  try [--wait]            把本地 main（合上 origin/main）推到 try/ 分支只跑 CI，不开 PR，提前看 Windows 的结果；--wait 等到结果后删掉这个分支",
  "  try --clean             删掉本机推的、CI 已经跑完的 try/ 分支；别的机器的、还在跑的只列出来",
  "  commit-part --list <文件…>   列出文件相对 HEAD 的每一处改动和编号",
  "  commit-part -m <标题> [-F <说明文件>] …   同一个文件里只提交自己的改动，不动工作区",
  "      --take <文件>:<编号,…>       只带这几处",
  "      --match <文件>:<正则>        只带增删的行匹配正则的那几处",
  "      --as <文件>=<准备好的文件>   两个人的改动挨在一起时，直接给出要提交的内容",
  "      --file <整个文件>           把这个文件整个带上（可重复，文件名以 - 开头或 PowerShell 下免写 --）",
  "      [--] <整个文件…>            这些文件整个带上，新增、删除、改名的两头都写（PowerShell 下裸 -- 会被吃掉，直接写文件或用 --file）",
  "      --dry-run                   只显示会提交什么",
  "  autoland [--dry-run] [--max-age <分钟>] [--max-commits <个数>]   推手的固定步骤：到门槛就 verify（需要时）、land、wait、关 issue、记 land-log，挂了写报警叫推手",
  "      --install / --uninstall   装上或去掉每 10 分钟跑一次的定时任务（Mac 用 launchd，Windows 用计划任务）",
  "  bring [<克隆目录>] [--dry-run]   把独立克隆里的提交搬回主工作区的本地 main，提交号不变；退出码 3 先在克隆里 pull --rebase，4 等别人提交，75 过一分钟再试",
  "  peer                    和另一台机器的本地 main 互相同步，提交号不变、不经 GitHub；对方地址写在 git config fuyu.peer（<ssh 主机>:<仓库目录>），没写就什么都不做",
  "  peer-follow             对方那台由 peer 经 ssh 调用，不手动跑",
  "  check-push、check-commit  git 钩子用",
  "",
  "任何命令带 --help 或 -h，以及不带参数的 land、commit-part，都只显示这份说明。",
].join("\n");

function parseKeepOpen(args) {
  const parts = [];
  let saw = false;
  for (let i = 0; i < args.length; i += 1) {
    if (args[i] !== "--keep-open") continue;
    saw = true;
    const start = parts.length;
    while (i + 1 < args.length && !args[i + 1].startsWith("--")) {
      i += 1;
      for (const token of args[i].split(",")) {
        const trimmed = token.trim();
        if (trimmed) parts.push(trimmed);
      }
    }
    if (parts.length === start) return { error: "--keep-open 后面要写正整数 issue 编号（逗号或空格分隔）。" };
  }
  if (!saw) return { keepOpen: [] };
  const numbers = new Set();
  for (const part of parts) {
    if (!/^[1-9]\d*$/.test(part)) return { error: `--keep-open 的值 "${part}" 不是正整数 issue 编号。` };
    numbers.add(Number(part));
  }
  return { keepOpen: [...numbers].sort((a, b) => a - b) };
}

export function landRequest(args) {
  if (!args.length) return { help: true };
  const unknown = args.find((arg) => arg.startsWith("-") && !LAND_OPTIONS.includes(arg));
  if (unknown) return { error: `land 不认识参数 ${unknown}。` };
  if (!args.includes("--yes")) return { error: "land 会推送并开 PR，确认要推就加上 --yes。" };
  const only = listOption(args, "--only");
  const upto = option(args, "--upto");
  if (only && !args.includes("--urgent")) return { error: "--only 把提交重新做一份，提交号变了，本地 main 之后合 origin/main 会冲突。先合入前面的提交用 --upto <提交号>；确实是紧急修复再加 --urgent。" };
  if (only && upto !== null) return { error: "--only 和 --upto 只能用一个。" };
  if (upto === "") return { error: "--upto 后面要写提交号。" };
  const kept = parseKeepOpen(args);
  if (kept.error) return { error: kept.error };
  return { options: { wait: args.includes("--wait"), bodyFile: option(args, "--body"), title: option(args, "--title"), only, upto, keepOpen: kept.keepOpen, unverified: args.includes("--unverified"), skipPostmerge: args.includes("--skip-postmerge") } };
}

function landTarget(upto) {
  const found = tryGit(["rev-parse", "--verify", "--quiet", `${upto ?? "HEAD"}^{commit}`]);
  if (!found.ok || !found.out) return null;
  tryGit(["fetch", "origin", INTEGRATION_BRANCH, "--quiet"]);
  const files = tryGit(["diff", "--name-only", `origin/${INTEGRATION_BRANCH}...${found.out}`]).out.split("\n").filter(Boolean);
  return { sha: found.out, files };
}

function landCommand(args) {
  const request = landRequest(args);
  if (request.options && !args.includes("--peer-offline") && followsPeer(process.cwd())) {
    console.error(`[land] ${ONE_EXIT}`);
    return 1;
  }
  if (request.options) {
    const { only, upto, unverified } = request.options;
    const target = only ? null : landTarget(upto);
    const refusal = target && verificationRefusal({ record: readRecord(), target: target.sha, files: target.files, unverified, only: Boolean(only) });
    if (refusal) {
      console.error(`[land] ${refusal}`);
      return 1;
    }
    return land(request.options);
  }
  if (request.error) console.error(`[land] ${request.error}\n`);
  console.log(HELP);
  return request.error ? 1 : 0;
}

function commitPartCommand(args) {
  if (args.length) return commitPart(args);
  console.log(HELP);
  return 0;
}

const COMMANDS = {
  land: landCommand,
  "commit-part": commitPartCommand,
  "postmerge-check": (args) => postmergeCheckCommand(args),
  wait: (args) => waitCommand(args),
  sync: () => {
    const code = sync();
    peerSync();
    return code;
  },
  try: (args) => tryCi({ wait: args.includes("--wait"), clean: args.includes("--clean") }),
  pending,
  verify: (args) => verifyCommand(args),
  autoland: (args) => autolandCommand(args),
  bring: (args) => bring(args),
  peer: () => peerCommand(),
  "peer-rewrite": (args) => peerRewrite(args),
  "peer-follow": (args) => followCommand(option(args, "--repo")),
  "check-push": () => checkPush(),
  "check-commit": () => checkCommit(),
};

export async function main(argv) {
  if (!argv.length || argv.includes("--help") || argv.includes("-h")) {
    console.log(HELP);
    return 0;
  }
  const run = COMMANDS[argv[0]];
  if (!run) {
    console.error(`[mq] 没有 ${argv[0]} 这个命令。\n`);
    console.log(HELP);
    return 1;
  }
  return run(argv.slice(1));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    process.exitCode = await main(process.argv.slice(2));
  } catch (error) {
    console.error(`[mq] ${error.message}`);
    process.exitCode = 1;
  }
}
