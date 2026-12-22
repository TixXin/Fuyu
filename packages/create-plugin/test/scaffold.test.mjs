import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { validateManifest } from "@fuyu/plugin-manifest";
import { SHARED_MODULES, SLOTS } from "@fuyu/plugin-base/protocol";
import { SERVICES, timersV1 } from "@fuyu/plugin-services";
import { assessTone, findGlyph, renderIcon } from "@fuyu/plugin-cli";
import { EXPERIMENTAL, FUYU_PACKAGES, SDK_VERSION, SERVICES_USED, SLOTS_USED, TOOLS, devDependencies, findCheckout, main, normalizeOptions, projectFiles, scaffold } from "@fuyu/create-plugin";
import { OPTIONS, REPO_ROOT, tempDir } from "./helpers.mjs";

test("options name the package @<owner>/<name> after the repository owner, with readable defaults", () => {
  const options = normalizeOptions({ ...OPTIONS, dir: "x" });
  assert.equal(options.packageName, "@someone/fuyu-pomodoro");
  assert.equal(options.repository, "github:SomeOne/fuyu-pomodoro");
  assert.deepEqual(options.displayName, { "zh-CN": "番茄钟", en: "Pomodoro" });
  assert.equal(options.css, "fuyu-pomodoro");
  assert.equal(options.checkout, findCheckout(REPO_ROOT));
  const plain = normalizeOptions({ owner: "ann", name: "2-clocks.v2" });
  assert.deepEqual(plain.displayName, { "zh-CN": "2 clocks v2", en: "2 clocks v2" });
  assert.equal(plain.css, "plugin-2-clocks-v2");
});

test("bad owners, names, repositories and the official scope are refused before anything is written", () => {
  assert.throws(() => normalizeOptions({ name: "x" }), /owner/);
  assert.throws(() => normalizeOptions({ owner: "-ann" }), /owner/);
  assert.throws(() => normalizeOptions({ owner: "ann", name: "Big Name" }), /name/);
  assert.throws(() => normalizeOptions({ owner: "ann", name: "clock." }), /not ending in/);
  assert.throws(() => normalizeOptions({ owner: "ann", repository: "not a repo" }), /repository/);
  assert.throws(() => normalizeOptions({ owner: "ann", repository: "github:bob/clock" }), /scope @ann must be the repository owner/);
  assert.throws(() => normalizeOptions({ owner: "fuyu" }), /reserved/);
  assert.throws(() => normalizeOptions({ owner: "ann", fuyu: tempDir("not-fuyu") }), /not a checkout of TixXin\/fuyu/);
});

test("every placeholder is filled, and display names are escaped inside the code", () => {
  const files = projectFiles(normalizeOptions({ ...OPTIONS, displayName: 'Say "hi" \\ now', dir: "x" }));
  for (const [path, text] of files) assert.doesNotMatch(text, /\{\{\w+\}\}/, path);
  assert.match(files.get("src/text.ts"), /title: "Say \\"hi\\" \\\\ now"/);
  assert.match(files.get("src/styles.css"), /^\.fuyu-pomodoro \{/);
  assert.deepEqual([...files.keys()], [".claude/skills/fuyu-plugin/SKILL.md", ".gitignore", "AGENTS.md", "assets/icon.svg", "CLAUDE.md", "eslint.config.mjs", "GEMINI.md", "LICENSE", "package.json", "README.md", "shots/sample.ts", "src/host.ts", "src/island.tsx", "src/settings.tsx", "src/styles.css", "src/text.ts", "src/timers.ts", "src/useTimers.ts", "tests/host.test.ts", "tsconfig.json"]);
});

test("the AI instructions name every service and slot, and point at reference docs that exist", () => {
  const options = normalizeOptions({ ...OPTIONS, dir: join(REPO_ROOT, "plugins", "x") });
  const files = projectFiles(options);
  const text = (path) => files.get(path).replaceAll("\r\n", "\n");
  const agents = text("AGENTS.md");
  for (const name of [...SERVICES, ...Object.keys(SLOTS)]) assert.ok(agents.includes(`| \`${name}\` |`), name);
  assert.match(agents, /`\.\.\/\.\.\/docs\/plugins\/`/);
  assert.match(agents, /from `@fuyu\/plugin-services`/);
  for (const name of agents.match(/`[a-z-]+\.md`/g).map((quoted) => quoted.slice(1, -1))) assert.ok(existsSync(join(REPO_ROOT, "docs", "plugins", name)), name);
  assert.match(text("CLAUDE.md"), /^@AGENTS\.md$/m);
  assert.match(text(".claude/skills/fuyu-plugin/SKILL.md"), /^---\nname: fuyu-plugin\ndescription: .+\n---\n/);
});

test("a new project starts with an icon in the official style, in a colour no official plugin uses", async () => {
  const icon = projectFiles(normalizeOptions({ ...OPTIONS, dir: "x" })).get("assets/icon.svg").replaceAll("\r\n", "\n");
  assert.equal(icon, renderIcon({ body: (await findGlyph("timer")).body, color: "#c76be0" }));
  assert.deepEqual(assessTone("#c76be0"), []);
});

test("the manifest passes as source in both development and market modes, and links Fuyu's packages from the checkout", () => {
  const options = normalizeOptions({ ...OPTIONS, dir: "x" });
  const pkg = JSON.parse(projectFiles(options).get("package.json"));
  assert.equal(validateManifest(pkg, { stage: "source", allowExperimental: true }).ok, true);
  assert.equal(validateManifest(pkg, { stage: "source", allowExperimental: false }).ok, true);
  assert.deepEqual(EXPERIMENTAL, []);
  assert.equal(pkg.fuyu.experimental, undefined);
  assert.equal(pkg.scripts.dev, "fuyu-plugin dev");
  assert.deepEqual(pkg.fuyu.slots, [...SLOTS_USED]);
  for (const slot of SLOTS_USED) assert.ok(SLOTS[slot], slot);
  assert.ok(SERVICES_USED.includes(timersV1.name));
  assert.deepEqual(pkg.fuyu.inject.required, [...SERVICES_USED]);
  for (const [name, path] of Object.entries(FUYU_PACKAGES)) assert.equal(pkg.devDependencies[name], `file:${join(options.checkout, path).split("\\").join("/")}`);
  const sources = [...projectFiles(options)].filter(([path]) => path.startsWith("src/")).map(([, text]) => text).join("\n");
  for (const name of SLOTS_USED) assert.ok(sources.includes(`ctx.slots.add("${name}"`), name);
  assert.deepEqual(Object.keys(pkg.fuyu.client), ["island", "settings"]);
  assert.doesNotMatch(sources, /ctx\.clients\.add\(/);
  for (const module of Object.keys(SHARED_MODULES)) assert.equal(pkg.devDependencies[module], undefined);
});

test("the tool versions follow the repository's own, so the template is checked with what it asks for", () => {
  const root = JSON.parse(readFileSync(join(REPO_ROOT, "package.json"), "utf8"));
  for (const [name, range] of Object.entries(TOOLS)) assert.equal(root.devDependencies[name], range, name);
});

test("the command line writes the project, refuses a folder that is not empty, and prints the next steps", async () => {
  const cwd = tempDir("cli");
  const lines = [];
  const io = { cwd, interactive: false, log: (text) => lines.push(text) };
  assert.equal(await main(["clock", "--owner", "ann", "--name", "clock"], io), 0);
  assert.ok(existsSync(join(cwd, "clock", "src", "host.ts")));
  assert.match(lines.join("\n"), /Created @ann\/clock in clock/);
  assert.match(lines.join("\n"), /npm install/);
  assert.match(lines.join("\n"), /^ {2}cd clock$/m);
  lines.length = 0;
  assert.equal(await main(["my plugins/时钟 一", "--owner", "ann", "--name", "clock"], io), 0);
  assert.match(lines.join("\n"), /^ {2}cd (["']).*时钟 一\1$/m);
  writeFileSync(join(cwd, "taken"), "");
  assert.throws(() => scaffold({ owner: "ann", dir: cwd }), /is not empty/);
  lines.length = 0;
  assert.equal( await main(["--help"], io), 0);
  assert.match(lines[0], /npm create fuyu-plugin@latest/);
});

test("services-and-slots.md documents every service in @fuyu/plugin-services and every slot in @fuyu/plugin-base/protocol", () => {
  const doc = readFileSync(join(REPO_ROOT, "docs", "plugins", "services-and-slots.md"), "utf8");
  for (const service of SERVICES) {
    assert.ok(doc.includes(`\`${service}\``), `missing service ${service} in services-and-slots.md`);
  }
  for (const slot of Object.keys(SLOTS)) {
    assert.ok(doc.includes(`\`${slot}\``), `missing slot ${slot} in services-and-slots.md`);
  }
});

test("standalone npm mode depends on fuyu-plugin and rewrites @fuyu/* imports in source files", () => {
  assert.equal(SDK_VERSION, "^2.4.0");
  assert.equal(findCheckout(undefined, { standalone: true }), null);
  assert.deepEqual(devDependencies(null), Object.fromEntries([["fuyu-plugin", "^2.4.0"], ...Object.entries(TOOLS)].sort(([a], [b]) => a.localeCompare(b))));
  const options = normalizeOptions({ ...OPTIONS, standalone: true, dir: "x" });
  assert.equal(options.checkout, null);
  const files = projectFiles(options);
  const pkg = JSON.parse(files.get("package.json"));
  assert.equal(pkg.devDependencies["fuyu-plugin"], "^2.4.0");
  for (const name of Object.keys(FUYU_PACKAGES)) assert.equal(pkg.devDependencies[name], undefined);
  for (const [path, text] of files) {
    if (!path.startsWith("src/")) continue;
    assert.doesNotMatch(text, /@fuyu\/plugin-(base|services)/, path);
  }
  assert.match(files.get("src/host.ts"), /from "fuyu-plugin"/);
  assert.match(files.get("src/host.ts"), /from "fuyu-plugin\/services"/);
  assert.match(files.get("src/island.tsx"), /from "fuyu-plugin"/);
  assert.doesNotMatch(files.get("README.md"), /file:/);
});

test("desktop-widget template scaffolds a valid desktop widget manifest consuming fuyu.weather/v1 optionally", () => {
  const options = normalizeOptions({ ...OPTIONS, template: "desktop-widget", dir: "dw" });
  const files = projectFiles(options);
  const pkg = JSON.parse(files.get("package.json"));
  assert.equal(validateManifest(pkg, { stage: "source", allowExperimental: false }).ok, true);
  assert.equal(pkg.fuyu.kind, "desktop-widget");
  assert.deepEqual(pkg.fuyu.slots, ["desktop.widget/v1"]);
  assert.deepEqual(pkg.fuyu.inject.optional, ["fuyu.weather/v1"]);
  assert.equal(pkg.fuyu.desktopWidgets.supportsFrameless, true);
  assert.equal(files.has("src/host.ts"), false);
  assert.match(files.get("src/island.tsx"), /ctx\.slots\.add\("desktop\.widget\/v1"/);
  assert.match(files.get("src/island.tsx"), /fuyuWeatherV1/);
});
