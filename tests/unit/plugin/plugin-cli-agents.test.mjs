import assert from "node:assert/strict";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { normalizeOptions, projectFiles, scaffold } from "../../../packages/create-plugin/src/index.mjs";
import { AGENT_RULES_BEGIN, AGENT_RULES_END, AGENT_RULES_OFF, agentDocsPath, agentRules, run, syncAgentRules } from "../../../packages/plugin-cli/src/index.mjs";

const REPO = fileURLToPath(new URL("../../../", import.meta.url));
const HELLO = fileURLToPath(new URL("../../../packages/plugin-cli/test/fixtures/hello", import.meta.url));
const OWNER = { owner: "SomeOne", name: "fuyu-water" };
const NPM_DOCS = "node_modules/fuyu-plugin/docs";

const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-agents-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let next = 0;

function folder(name) {
  const dir = join(scratch, `${++next}`, name);
  mkdirSync(dir, { recursive: true });
  return dir;
}

function hello(agents) {
  const dir = join(folder("hello"), "plugin");
  cpSync(HELLO, dir, { recursive: true });
  if (agents !== undefined) writeFileSync(join(dir, "AGENTS.md"), agents);
  return dir;
}

function capture(cwd) {
  const stdout = [];
  const stderr = [];
  return {
    io: { cwd, env: {}, stdout: { write: (text) => stdout.push(text) }, stderr: { write: (text) => stderr.push(text) } },
    stdout: () => stdout.join(""),
    stderr: () => stderr.join(""),
  };
}

const read = (dir) => readFileSync(join(dir, "AGENTS.md"), "utf8");

function blockOf(text) {
  const plain = text.replaceAll("\r\n", "\n");
  return plain.slice(plain.indexOf(AGENT_RULES_BEGIN), plain.indexOf(AGENT_RULES_END) + AGENT_RULES_END.length);
}

test("a new project's AGENTS.md opens with the block dev and check keep, pointing at the docs of the SDK it installs", () => {
  const standalone = projectFiles(normalizeOptions({ ...OWNER, standalone: true, dir: folder("standalone") }));
  assert.equal(blockOf(standalone.get("AGENTS.md")), agentRules({ docs: NPM_DOCS }));
  assert.ok(standalone.get("AGENTS.md").replaceAll("\r\n", "\n").startsWith(`# AGENTS.md\n\n${AGENT_RULES_BEGIN}\n`));
  const inRepo = projectFiles(normalizeOptions({ ...OWNER, dir: join(REPO, "plugins", "x") }));
  assert.equal(blockOf(inRepo.get("AGENTS.md")), agentRules({ docs: "../../docs/plugins" }));
  assert.equal(standalone.get("CLAUDE.md").trim(), "@AGENTS.md");
  assert.equal(standalone.get("GEMINI.md").trim(), "@./AGENTS.md");
  for (const name of agentRules().match(/`[a-z-]+\.md`/g).map((quoted) => quoted.slice(1, -1))) assert.ok(existsSync(join(REPO, "docs", "plugins", name)), name);
});

test("dev and check find a fresh project's block current, whether it installs fuyu-plugin or links a Fuyu checkout", () => {
  for (const input of [{ standalone: true }, { fuyu: REPO }]) {
    const { options } = scaffold({ ...OWNER, ...input, dir: join(folder("fresh"), "project") });
    const before = read(options.dir);
    assert.deepEqual(syncAgentRules(options.dir), { file: join(options.dir, "AGENTS.md"), status: "current" });
    assert.equal(read(options.dir), before);
  }
  const linked = scaffold({ ...OWNER, fuyu: REPO, dir: join(folder("linked"), "project") }).options.dir;
  assert.equal(agentDocsPath(linked), join(REPO, "docs", "plugins").split("\\").join("/"));
});

test("dev adds the block to the end of an old project's AGENTS.md and leaves the author's text as it was", async () => {
  for (const eol of ["\n", "\r\n"]) {
    const mine = ["# AGENTS.md", "", "Use the weather API from example.com; keep the page under 300 points tall.", ""].join(eol);
    const dir = hello(mine);
    const dataDir = folder("data");
    const first = capture(dir);
    assert.equal(await run(["dev", "--once", "--data-dir", dataDir], first.io), 0, first.stderr());
    assert.match(first.stderr(), /added the fuyu-plugin block to the end of AGENTS\.md/);
    const after = read(dir);
    assert.equal(after.slice(0, mine.length), mine);
    assert.equal(after.slice(mine.length), `${eol}${agentRules({ docs: NPM_DOCS }).replaceAll("\n", eol)}${eol}`);
    const second = capture(dir);
    assert.equal(await run(["dev", "--once", "--data-dir", dataDir], second.io), 0, second.stderr());
    assert.doesNotMatch(second.stderr(), /fuyu-plugin block/);
    assert.equal(read(dir), after);
  }
});

test("check rewrites an outdated block in place, keeps the text around it, and keeps --json output pure", async () => {
  const before = "# Notes\n\nMy own rule above.\n\n";
  const behind = "\n\nMy own rule below.\n";
  const dir = hello(`${before}${AGENT_RULES_BEGIN}\n## Old rules\n\nRead docs/plugins/old.md.\n${AGENT_RULES_END}${behind}`);
  const out = capture(dir);
  await run(["check", "--json"], out.io);
  assert.equal(JSON.parse(out.stdout()).ok, true);
  assert.match(out.stderr(), /updated the fuyu-plugin block in AGENTS\.md/);
  assert.equal(read(dir), `${before}${agentRules({ docs: NPM_DOCS })}${behind}`);
});

test("a broken block, the off switch and a missing AGENTS.md are left alone", async () => {
  const broken = [
    `# Notes\n\n${AGENT_RULES_BEGIN}\nhalf a block\n`,
    `# Notes\n\n${AGENT_RULES_END}\n${AGENT_RULES_BEGIN}\n`,
    `${agentRules()}\n\n${agentRules()}\n`,
  ];
  for (const text of broken) {
    const dir = hello(text);
    assert.equal(syncAgentRules(dir).status, "damaged");
    assert.equal(read(dir), text);
  }
  const damaged = hello(broken[0]);
  const out = capture(damaged);
  await run(["check"], out.io);
  assert.match(out.stderr(), /left AGENTS\.md alone: its fuyu-plugin block needs one BEGIN and one END marker/);
  const off = hello(`# Notes\n\n${AGENT_RULES_OFF}\n`);
  assert.equal(syncAgentRules(off).status, "off");
  assert.equal(read(off), `# Notes\n\n${AGENT_RULES_OFF}\n`);
  const none = hello();
  assert.equal(syncAgentRules(none).status, "missing");
  assert.equal(existsSync(join(none, "AGENTS.md")), false);
});

test("the block points at the SDK's own docs unless the project links a Fuyu checkout that has them", () => {
  const dir = folder("links");
  const write = (devDependencies) => writeFileSync(join(dir, "package.json"), JSON.stringify({ name: "@someone/x", devDependencies }));
  write({ "fuyu-plugin": "^2.3.0" });
  assert.equal(agentDocsPath(dir), NPM_DOCS);
  write({ "@fuyu/plugin-cli": `file:${join(REPO, "packages", "plugin-cli").split("\\").join("/")}` });
  assert.equal(agentDocsPath(dir), join(REPO, "docs", "plugins").split("\\").join("/"));
  write({ "@fuyu/plugin-cli": `file:${join(dir, "nowhere", "packages", "plugin-cli").split("\\").join("/")}` });
  assert.equal(agentDocsPath(dir), NPM_DOCS);
});
