import { relative, resolve } from "node:path";
import { createInterface } from "node:readline/promises";
import { parseArgs } from "node:util";
import { nameProblem, ownerProblem, scaffold } from "./scaffold.mjs";
import { TEMPLATES, TEMPLATE_SPECS } from "./templates.mjs";

const HELP = `Usage: npm create fuyu-plugin@latest [folder] -- [options]

Creates a TypeScript plugin for Fuyu's plugin platform v3 from a template, with type checking,
lint rules and a test. Without --template it asks which one.

Templates:
${TEMPLATES.map((name) => `  ${name.padEnd(18)}${TEMPLATE_SPECS[name].summary.en}`).join("\n")}

Options:
  --owner <name>          your GitHub user or organization (the package is @<owner>/<name>)
  --name <name>           the plugin's name (default: my-plugin)
  --template <name>       one of the templates above (default: island)
  --repository <repo>     default: github:<owner>/<name>
  --display-name <text>   the name people see, in English
  --display-name-zh <text>  the name people see, in Chinese (default: the English one)
  --fuyu <folder>         a checkout of TixXin/fuyu to link @fuyu/* packages from
  --standalone            use fuyu-plugin from npm even inside a TixXin/fuyu checkout
  --yes                   do not ask, use the options and defaults
  --help`;

export function templateChoice(answer) {
  const text = answer.trim();
  if (text === "") return TEMPLATES[0];
  const number = Number(text);
  if (Number.isInteger(number) && number >= 1 && number <= TEMPLATES.length) return TEMPLATES[number - 1];
  return TEMPLATES.includes(text) ? text : null;
}

function templateMenu() {
  return TEMPLATES.map((name, index) => {
    const { summary } = TEMPLATE_SPECS[name];
    return `  ${index + 1}. ${name.padEnd(17)}${summary.en}\n     ${" ".repeat(17)}${summary["zh-CN"]}`;
  }).join("\n");
}

const OPTIONS = {
  owner: { type: "string" },
  name: { type: "string" },
  template: { type: "string" },
  repository: { type: "string" },
  "display-name": { type: "string" },
  "display-name-zh": { type: "string" },
  fuyu: { type: "string" },
  standalone: { type: "boolean" },
  yes: { type: "boolean" },
  help: { type: "boolean", short: "h" },
};

async function askUntil(ask, log, question, problemOf, fallback = "") {
  for (;;) {
    const answer = (await ask(fallback ? `${question} [${fallback}]: ` : `${question}: `)).trim() || fallback;
    const problem = problemOf(answer);
    if (!problem) return answer;
    log(`  ${problem}`);
  }
}

async function fillIn(input, io) {
  const rl = io.ask ? null : createInterface({ input: process.stdin, output: process.stdout });
  const ask = io.ask ?? ((question) => rl.question(question));
  const until = (...args) => askUntil(ask, io.log, ...args);
  try {
    input.owner ??= await until("GitHub owner (you or your organization)", ownerProblem);
    input.name ??= await until("Plugin name", nameProblem, "my-plugin");
    if (input.template === undefined) {
      io.log(`Template / 模板:\n${templateMenu()}`);
      const answer = await until(`Pick one, 1-${TEMPLATES.length} or a name`, (text) => (templateChoice(text) ? null : `one of ${TEMPLATES.join(", ")}`), "1");
      input.template = templateChoice(answer);
    }
    input.displayName ??= (await ask("Name people see, in English [from the plugin name]: ")).trim();
    input.displayNameZh ??= (await ask("Name people see, in Chinese [same as English]: ")).trim();
  } finally {
    rl?.close();
  }
}

export function shellPath(path, platform = process.platform) {
  if (platform === "win32") return /[^\p{L}\p{N}_.:\\/+-]/u.test(path) ? `"${path}"` : path;
  return /[^\p{L}\p{N}_./:@+-]/u.test(path) ? `'${path.replaceAll("'", "'\\''")}'` : path;
}

export async function main(argv = process.argv.slice(2), io = { cwd: process.cwd(), interactive: process.stdin.isTTY, log: console.log }) {
  const { values, positionals } = parseArgs({ args: argv, options: OPTIONS, allowPositionals: true });
  if (values.help) {
    io.log(HELP);
    return 0;
  }
  const input = {
    owner: values.owner,
    name: values.name,
    template: values.template,
    repository: values.repository,
    displayName: values["display-name"],
    displayNameZh: values["display-name-zh"],
    fuyu: values.fuyu,
    standalone: values.standalone,
  };
  if (!values.yes && io.interactive) await fillIn(input, io);
  input.dir = resolve(io.cwd, positionals[0] ?? input.name ?? "my-plugin");
  const { options, written } = scaffold(input);
  const folder = relative(io.cwd, options.dir) || ".";
  io.log(`\nCreated ${options.packageName} in ${folder}:`);
  for (const path of written) io.log(`  ${path}`);
  if (options.checkout) io.log(`\nFuyu's packages are linked from ${options.checkout}.`);
  io.log(`\nNext:\n  cd ${shellPath(folder)}\n  npm install\n  npm run typecheck && npm run lint && npm run check`);
  return 0;
}
