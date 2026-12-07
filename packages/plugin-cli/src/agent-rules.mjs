import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative, resolve, sep } from "node:path";

export const AGENT_RULES_FILE = "AGENTS.md";
export const AGENT_RULES_BEGIN = "<!-- BEGIN:fuyu-plugin-agent-rules -->";
export const AGENT_RULES_END = "<!-- END:fuyu-plugin-agent-rules -->";
export const AGENT_RULES_OFF = "<!-- fuyu-plugin-agent-rules: off -->";
export const SDK_DOCS = "node_modules/fuyu-plugin/docs";

export function agentRules({ docs = SDK_DOCS } = {}) {
  return [
    AGENT_RULES_BEGIN,
    "## Read the docs of the installed Fuyu plugin SDK",
    "",
    "The SDK changes between versions, so names you remember may be gone or new. The reference for the installed",
    `\`fuyu-plugin\` is in \`${docs}/\` (in Chinese).`,
    "Where your memory or the rest of this file disagrees with it about the SDK, trust the reference. Start at",
    "`README.md`, then:",
    "",
    "- `services-and-slots.md`: every service, slot and `ctx` member. Look names up there; never guess them.",
    "- `package.md`: every `package.json` field. `cli.md`: every `fuyu-plugin` command.",
    "- `debugging.md`: the plugin's log from Fuyu while `npm run dev` runs; fix every `error` and `failed:` line.",
    "- After each change, `npx fuyu-plugin reload` builds, has Fuyu load the plugin and prints whether it runs and why",
    "  not. `npx fuyu-plugin dev-mcp` serves the same debugging tools over MCP; `debugging.md` shows how to connect it.",
    "- `errors.md`: what each code in brackets from `npm run check` means, such as `[engines]`, and how to fix it.",
    "",
    "`fuyu-plugin dev` and `fuyu-plugin check` rewrite this block to match the installed SDK: write your own notes",
    "outside it, and commit it with your work.",
    AGENT_RULES_END,
  ].join("\n");
}

function readJson(file) {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

export function agentDocsPath(dir) {
  const root = resolve(dir);
  const pkg = readJson(join(root, "package.json"));
  const spec = { ...pkg?.dependencies, ...pkg?.devDependencies }["@fuyu/plugin-cli"];
  if (typeof spec !== "string" || !spec.startsWith("file:")) return SDK_DOCS;
  const checkout = resolve(root, spec.slice("file:".length), "..", "..");
  const docs = join(checkout, "docs", "plugins");
  if (!existsSync(docs)) return SDK_DOCS;
  const inside = !relative(checkout, root).startsWith("..");
  return (inside ? relative(root, docs) : docs).split(sep).join("/");
}

function count(text, marker) {
  return text.split(marker).length - 1;
}

function same(a, b) {
  return a.replaceAll("\r\n", "\n") === b.replaceAll("\r\n", "\n");
}

export function syncAgentRules(dir, { dryRun = false } = {}) {
  const file = join(resolve(dir), AGENT_RULES_FILE);
  if (!existsSync(file)) return { file, status: "missing" };
  const text = readFileSync(file, "utf8");
  if (text.includes(AGENT_RULES_OFF)) return { file, status: "off" };
  const eol = text.includes("\r\n") ? "\r\n" : "\n";
  const block = agentRules({ docs: agentDocsPath(dir) }).replaceAll("\n", eol);
  const begins = count(text, AGENT_RULES_BEGIN);
  const ends = count(text, AGENT_RULES_END);
  if (begins === 0 && ends === 0) {
    const gap = text === "" ? "" : text.endsWith("\n") ? eol : `${eol}${eol}`;
    if (!dryRun) writeFileSync(file, `${text}${gap}${block}${eol}`);
    return { file, status: "added" };
  }
  const start = text.indexOf(AGENT_RULES_BEGIN);
  const stop = text.indexOf(AGENT_RULES_END);
  if (begins !== 1 || ends !== 1 || stop < start) return { file, status: "damaged" };
  const end = stop + AGENT_RULES_END.length;
  if (same(text.slice(start, end), block)) return { file, status: "current" };
  if (!dryRun) writeFileSync(file, `${text.slice(0, start)}${block}${text.slice(end)}`);
  return { file, status: "updated" };
}

const NOTES = {
  added: `added the fuyu-plugin block to the end of ${AGENT_RULES_FILE}: it points AI agents at the docs of the installed SDK`,
  updated: `updated the fuyu-plugin block in ${AGENT_RULES_FILE} to match the installed SDK`,
  damaged: `left ${AGENT_RULES_FILE} alone: its fuyu-plugin block needs one BEGIN and one END marker, in that order; delete what is left of the block to get a new one, or add ${AGENT_RULES_OFF} to keep it out`,
};

export function keepAgentRules(dir, write) {
  try {
    const result = syncAgentRules(dir);
    if (NOTES[result.status]) write(`${NOTES[result.status]}\n`);
    return result;
  } catch (error) {
    write(`could not update ${AGENT_RULES_FILE}: ${error instanceof Error ? error.message : String(error)}\n`);
    return { file: join(resolve(dir), AGENT_RULES_FILE), status: "failed" };
  }
}
