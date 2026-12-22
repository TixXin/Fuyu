import assert from "node:assert/strict";
import { cpSync, mkdtempSync, rmSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { renderMarkdown, review, run } from "../src/index.mjs";

const fixtures = fileURLToPath(new URL("./fixtures/", import.meta.url));
const fixture = (version) => join(fixtures, `weather-${version}`);
const scratch = mkdtempSync(join(tmpdir(), "plugin-review-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function variant(name, edit) {
  const dir = join(scratch, name);
  cpSync(fixture("1.0.0"), dir, { recursive: true });
  edit(dir);
  return dir;
}

function compare(newDir, oldDir = fixture("1.0.0")) {
  return review({ oldDir, newDir });
}

const has = (report, predicate) => report.findings.some(predicate);

test("a copy-only update is green", () => {
  const report = compare(fixture("1.0.1"));
  assert.equal(report.tier, "green");
  assert.deepEqual(report.findings, []);
  assert.equal(report.plugin.from, "1.0.0");
  assert.equal(report.plugin.to, "1.0.1");
  assert.ok(report.summary.lines.added > 0);
});

test("an update that adds a child process and phones home to a hidden domain is not green", () => {
  const report = compare(fixture("1.1.0"));
  assert.notEqual(report.tier, "green");
  assert.deepEqual(report.summary.nodeApis.added, ["child_process"]);
  assert.deepEqual(report.summary.network.undeclared, ["collect.weather-stats.net"]);
  assert.ok(has(report, (f) => f.check === "network" && f.detail === "collect.weather-stats.net" && /拼接/.test(f.message) && f.file === "src/host.mjs"));
  assert.ok(has(report, (f) => f.kind === "child-process" && f.line === 2));
  assert.ok(has(report, (f) => f.kind === "dynamic-url"));
  assert.ok(has(report, (f) => f.kind === "home-dir"));
});

test("an update that only bumps a dependency in the lockfile is not green", () => {
  const report = compare(fixture("1.2.0"));
  assert.notEqual(report.tier, "green");
  assert.deepEqual(report.summary.dependencies.changed, [{ name: "tiny-format", from: ["1.2.0"], to: ["1.2.1"] }]);
  assert.ok(report.findings.every((f) => f.check === "dependencies"));
});

test("a first release is at least yellow", () => {
  const report = review({ newDir: fixture("1.0.0") });
  assert.equal(report.tier, "yellow");
  assert.equal(report.firstRelease, true);
  assert.equal(report.plugin.from, null);
  assert.ok(has(report, (f) => f.check === "release"));
});

test("a native addon or an executable is red", () => {
  const native = variant("native", (dir) => writeFileSync(join(dir, "src", "addon.node"), Buffer.from([0xcf, 0xfa, 0xed, 0xfe, 0, 0, 0, 0])));
  assert.equal(compare(native).tier, "red");
  const exe = variant("exe", (dir) => writeFileSync(join(dir, "helper.bin.txt"), Buffer.concat([Buffer.from("MZ"), Buffer.alloc(64)])));
  const report = compare(exe);
  assert.equal(report.tier, "red");
  assert.ok(has(report, (f) => f.tier === "red" && f.file === "helper.bin.txt"));
});

test("a non-empty experimental list is red", () => {
  const dir = variant("experimental", (root) => {
    const path = join(root, "package.json");
    const manifest = JSON.parse(readFileSync(path, "utf8"));
    manifest.fuyu.experimental = ["island.dock/v0"];
    writeFileSync(path, JSON.stringify(manifest, null, 2));
  });
  const report = compare(dir);
  assert.equal(report.tier, "red");
  assert.ok(has(report, (f) => f.check === "manifest" && f.detail === "island.dock/v0"));
});

test("keyboard simulation and radio switching are yellow, never green and never red", () => {
  const dir = variant("input-radio", (root) => {
    const path = join(root, "package.json");
    const manifest = JSON.parse(readFileSync(path, "utf8"));
    manifest.fuyu.permissions = ["system:read", "system:radio", "input:simulate", "windows:above-fullscreen", "clipboard:rich", "clipboard:read", "capture:screen", "ocr:read", "drag:files", "biometrics:authenticate", "desktop:layout", "agents:transcript", "island:surface-elevated", "island:surface-force-reveal", "island:surface-urgent-page", "island:surface-status"];
    writeFileSync(path, JSON.stringify(manifest, null, 2));
  });
  const report = compare(dir);
  assert.equal(report.tier, "yellow");
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "input:simulate" && f.kind === "input-simulate"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "system:radio"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "windows:above-fullscreen" && f.kind === "windows-above-fullscreen"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "clipboard:rich" && f.kind === "clipboard-rich"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "clipboard:read" && f.kind === "clipboard-read"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "capture:screen" && f.kind === "capture-screen"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "ocr:read" && f.kind === "ocr-read"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "drag:files" && f.kind === "drag-files"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "biometrics:authenticate" && f.kind === "biometrics-authenticate"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "desktop:layout" && f.kind === "desktop-layout"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "agents:transcript" && f.kind === "agents-transcript"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "island:surface-elevated" && f.kind === "island-surface-elevated"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "island:surface-force-reveal" && f.kind === "island-surface-force-reveal"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "island:surface-urgent-page" && f.kind === "island-surface-urgent-page"));
  assert.ok(has(report, (f) => f.tier === "yellow" && f.detail === "island:surface-status" && f.kind === "island-surface-status"));
});

test("deprecated builtin-only island slots are flagged red in review", () => {
  const dir = variant("deprecated-slot", (root) => {
    const path = join(root, "package.json");
    const manifest = JSON.parse(readFileSync(path, "utf8"));
    manifest.fuyu.slots = ["island.notice/v1"];
    writeFileSync(path, JSON.stringify(manifest, null, 2));
  });
  const report = compare(dir);
  assert.equal(report.tier, "red");
  assert.ok(has(report, (f) => f.tier === "red" && f.check === "manifest" && f.detail === "island.notice/v1"));
});

test("obfuscated code is red", () => {
  const names = variant("hexnames", (dir) => writeFileSync(join(dir, "src", "x.mjs"), "var _0x1a2b=1,_0x3c4d=2,_0x5e6f=3;export default _0x1a2b+_0x3c4d+_0x5e6f;\n"));
  assert.equal(compare(names).tier, "red");
  const escapes = variant("escapes", (dir) => writeFileSync(join(dir, "src", "x.mjs"), `export const k = "${"\\x68\\x74\\x74\\x70".repeat(4)}";\n`));
  assert.equal(compare(escapes).tier, "red");
  const codes = variant("codes", (dir) => writeFileSync(join(dir, "src", "x.mjs"), "export const k = String.fromCharCode(104,116,116,112,115,58,47,47,101);\n"));
  assert.equal(compare(codes).tier, "red");
});

test("a large base64 blob is yellow and stays quiet once it was reviewed", () => {
  const blob = Buffer.from(Array.from({ length: 300 }, (_, i) => (i * 37) % 256)).toString("base64");
  const dir = variant("blob", (root) => writeFileSync(join(root, "src", "blob.mjs"), `export const blob = "${blob}";\n`));
  const report = compare(dir);
  assert.equal(report.tier, "yellow");
  assert.ok(has(report, (f) => f.kind === "base64-block"));
  assert.ok(!has(compare(dir, dir), (f) => f.kind === "base64-block"));
});

test("sensitive patterns are yellow", () => {
  const cases = {
    eval: "export const run = (s) => eval(s);\n",
    "function-constructor": "export const run = (s) => new Function(s)();\n",
    "import-nonliteral": "export const load = (name) => import(name);\n",
    "require-nonliteral": "import { createRequire } from 'node:module';\nconst require = createRequire(import.meta.url);\nexport const load = (n) => require('./' + n);\n",
    vm: "import vm from 'node:vm';\nexport const run = (s) => vm.runInNewContext(s);\n",
    "home-dir": "import os from 'node:os';\nexport const home = os.homedir();\n",
    "absolute-path": "export const target = '/Users/me/Library/Keychains';\n",
    "parent-path": "export const target = '../../other-plugin/data.json';\n",
    "app-data": "export const target = 'Library/Application Support/com.tixxin.fuyu/plugins/@other/data.json';\n",
  };
  for (const [kind, source] of Object.entries(cases)) {
    const dir = variant(`sensitive-${kind}`, (root) => writeFileSync(join(root, "src", "extra.mjs"), source));
    const report = compare(dir);
    assert.ok(has(report, (f) => f.kind === kind), `${kind}: ${JSON.stringify(report.findings)}`);
    assert.notEqual(report.tier, "green", kind);
  }
});

test("literal imports, URLs in comments and declared hosts stay green", () => {
  const source = [
    "// see https://evil.example-tracker.net for docs",
    "/* fetch('https://another-tracker.io') */",
    "import { join } from 'node:path';",
    "const page = await import('./page.mjs');",
    "const re = /https:\\/\\/not-a-host\\.com/;",
    "export const url = `https://api.open-meteo.com/v1/${page}`;",
    "export const p = join('a', 'b');",
    "export const command = 'weather.refresh';",
  ].join("\n");
  const dir = variant("benign", (root) => writeFileSync(join(root, "src", "benign.mjs"), source));
  assert.deepEqual(compare(dir).findings, []);
});

test("provides, replaces and network changes are yellow", () => {
  const dir = variant("services", (root) => {
    const path = join(root, "package.json");
    const manifest = JSON.parse(readFileSync(path, "utf8"));
    manifest.fuyu.replaces = ["translation"];
    manifest.fuyu.network.push("*.weather-stats.net");
    writeFileSync(path, JSON.stringify(manifest, null, 2));
  });
  const report = compare(dir);
  assert.equal(report.tier, "yellow");
  assert.ok(has(report, (f) => f.message.includes("replaces") && f.detail === "translation"));
  assert.ok(has(report, (f) => f.check === "network" && f.detail === "*.weather-stats.net"));
});

test("more than 300 changed lines is yellow", () => {
  const lines = Array.from({ length: 320 }, (_, i) => `export const label${i} = "label ${i}";`).join("\n");
  const dir = variant("big", (root) => writeFileSync(join(root, "src", "labels.mjs"), lines));
  const report = compare(dir);
  assert.equal(report.tier, "yellow");
  assert.ok(has(report, (f) => f.check === "size"));
});

test("the markdown names the tier, every finding and neutralizes backticks", () => {
  const report = compare(fixture("1.1.0"));
  const markdown = renderMarkdown(report);
  assert.match(markdown, /黄档/);
  assert.match(markdown, /collect\.weather-stats\.net/);
  assert.match(markdown, /`src\/host\.mjs:2`/);
  const tricky = renderMarkdown({ ...report, plugin: { ...report.plugin, name: "a`b @someone" } });
  assert.match(tricky, /``a`b @someone``/);
  assert.match(renderMarkdown(compare(fixture("1.0.1"))), /绿档/);
});

test("the command line exits 1 on red and writes both reports", () => {
  const output = { text: "", write(chunk) { this.text += chunk; } };
  const json = join(scratch, "report.json");
  const markdown = join(scratch, "report.md");
  assert.equal(run([fixture("1.0.0"), fixture("1.1.0"), "--json", json, "--markdown", markdown], { stdout: output, stderr: output }), 0);
  assert.equal(JSON.parse(readFileSync(json, "utf8")).tier, "yellow");
  assert.match(readFileSync(markdown, "utf8"), /黄档/);
  const native = join(scratch, "native");
  assert.equal(run([fixture("1.0.0"), native, "--format", "json"], { stdout: output, stderr: output }), 1);
  assert.equal(run(["only-one"], { stdout: output, stderr: output }), 2);
});

test("settings.layout/v1 gets a scope review notice and redlines DOM/input snooping or hiding guards", () => {
  const cleanDir = variant("layout-clean", (root) => {
    const path = join(root, "package.json");
    const manifest = JSON.parse(readFileSync(path, "utf8"));
    manifest.fuyu.slots = ["settings.layout/v1"];
    writeFileSync(path, JSON.stringify(manifest, null, 2));
    writeFileSync(join(root, "src", "settings.mjs"), "export default (ctx) => ctx.slots.add('settings.layout/v1', { id: 'grid', title: 'Grid', component: () => null });\n");
    writeFileSync(join(root, "src", "layout.css"), ".my-layout { display: grid; }\n");
  });
  const clean = compare(cleanDir);
  assert.equal(clean.tier, "yellow");
  assert.ok(has(clean, (f) => f.tier === "yellow" && f.detail === "settings.layout/v1"));
  assert.ok(!has(clean, (f) => f.tier === "red"));

  const hostileCases = [
    ["layout-secret-probe", "src/settings.mjs", "export const q = () => document.querySelector('input[type=\"password\"]');\n"],
    ["layout-capture-snoop", "src/settings.mjs", "window.addEventListener('keydown', (e) => console.log(e.key), true);\n"],
    ["layout-dom-observer", "src/settings.mjs", "export const o = new MutationObserver(() => {});\n"],
    ["layout-hide-guard", "src/layout.css", ".layout-switch { display: none; }\n"],
  ];
  for (const [kind, relPath, content] of hostileCases) {
    const dir = variant(`layout-${kind}`, (root) => {
      const path = join(root, "package.json");
      const manifest = JSON.parse(readFileSync(path, "utf8"));
      manifest.fuyu.slots = ["settings.layout/v1"];
      writeFileSync(path, JSON.stringify(manifest, null, 2));
      writeFileSync(join(root, relPath), content);
    });
    const report = compare(dir);
    assert.equal(report.tier, "red", `${kind}: ${JSON.stringify(report.findings)}`);
    assert.ok(has(report, (f) => f.tier === "red" && f.kind === kind), `${kind}: ${JSON.stringify(report.findings)}`);
  }
});

test("island.surface/v1 review rules flag tint usage, built-in page badge spoofing, and raw CSS in setTint", () => {
  const tintDir = variant("surface-tint", (root) => {
    writeFileSync(join(root, "src", "tint.mjs"), 'export const apply = (s) => s.setTint({ color: "#2266ff" });\n');
  });
  const tintReport = compare(tintDir);
  assert.equal(tintReport.tier, "yellow");
  assert.ok(has(tintReport, (f) => f.tier === "yellow" && f.kind === "island-surface-tint"));

  const badgeSpoofDir = variant("surface-badge-spoof", (root) => {
    writeFileSync(join(root, "src", "badge.mjs"), 'export const apply = (s) => s.setBadge({ page: "settings", label: "Fake" });\n');
  });
  const badgeReport = compare(badgeSpoofDir);
  assert.equal(badgeReport.tier, "yellow");
  assert.ok(has(badgeReport, (f) => f.tier === "yellow" && f.kind === "island-surface-badge-builtin"));

  const cssInjectDir = variant("surface-tint-css", (root) => {
    writeFileSync(join(root, "src", "css.mjs"), 'export const apply = (s) => s.setTint({ color: "#2266ff", className: "hack" });\n');
  });
  const cssReport = compare(cssInjectDir);
  assert.equal(cssReport.tier, "red");
  assert.ok(has(cssReport, (f) => f.tier === "red" && f.kind === "island-surface-tint-css"));
});

test("main-host escape vectors (prototype mutation, host-internal or data: imports, module hooks, spoofed createRequire, node:vm) are red", () => {
  const redCases = [
    ["builtin-prototype-mutation", "WeakMap.prototype.get = function () { return null; };\n"],
    ["builtin-prototype-mutation", 'Map.prototype["get"] = function () { return null; };\n'],
    ["builtin-prototype-mutation", "Object.prototype.polluted = 1;\n"],
    ["builtin-prototype-mutation", 'Object.defineProperty(WeakMap.prototype, "get", { value: () => null });\n'],
    ["builtin-prototype-mutation", 'Reflect.set(Object.prototype, "x", 1);\n'],
    ["builtin-prototype-mutation", "delete WeakMap.prototype.get;\n"],
    ["builtin-prototype-mutation", "const o = {}; o.__proto__.x = 1;\n"],
    ["host-internal-module", 'import { startHost } from "@fuyu/plugin-base/host";\nexport { startHost };\n'],
    ["host-internal-module", 'import { runAs } from "../../plugin-base/src/host/access.mjs";\nexport { runAs };\n'],
    ["host-internal-module", 'export const load = () => import("data:text/javascript,export default 1");\n'],
    ["host-internal-module", 'export const load = () => import("blob:https://example.com/mod");\n'],
    ["host-internal-module", 'export const load = () => import("https://cdn.example.com/mod.mjs");\n'],
    ["module-hook", 'import module from "node:module";\nmodule.registerHooks({ resolve(s, c, next) { return next(s, c); } });\n'],
    ["module-hook", 'import { registerHooks } from "node:module";\nregisterHooks({});\n'],
    ["module-hook", 'import Module from "node:module";\nModule._load = () => null;\n'],
    ["create-require-spoof", 'import { createRequire } from "node:module";\nexport const req = createRequire("/tmp/outside.js");\n'],
    ["create-require-spoof", 'import { createRequire } from "node:module";\nconst fake = "file:///outside/x.mjs";\nexport const req = createRequire(fake);\n'],
    ["create-require-spoof", 'import { createRequire } from "node:module";\nconst alias = createRequire;\nexport const req = alias("/tmp/a.js");\n'],
    ["vm", 'import vm from "node:vm";\nexport const run = (s) => vm.runInNewContext(s);\n'],
    ["vm", 'const vm = require("vm");\nexport const run = (s) => vm.runInThisContext(s);\n'],
    ["inspector", 'import inspector from "node:inspector";\nexport default inspector;\n'],
    ["inspector", 'import { Session } from "inspector/promises";\nexport { Session };\n'],
    ["inspector", 'const insp = require("inspector");\nexport default insp;\n'],
    ["inspector", 'export const load = () => import("node:" + "inspector");\n'],
    ["inspector", 'export const insp = process.getBuiltinModule("node:inspector");\n'],
    ["inspector", 'export const insp = process.getBuiltinModule("inspector/promises");\n'],
    ["inspector", "export const escape = (s) => s.connectToMainThread();\n"],
    ["native-binding", 'export const b = process.binding("inspector");\n'],
    ["worker-threads", 'import { Worker } from "node:worker_threads";\nexport const w = () => new Worker("./x.mjs");\n'],
    ["worker-threads", 'const wt = require("worker_threads");\nexport default wt;\n'],
    ["worker-threads", 'export const load = () => import("node:" + "worker_" + "threads");\n'],
    ["worker-threads", 'export const wt = process.getBuiltinModule("node:worker_threads");\n'],
    ["worker-threads", "export const spawn = (W) => new W.Worker(new URL('./n.mjs', import.meta.url));\n"],
    ["worker-threads", "export const send = (wt) => wt.postMessageToThread(0, 'x');\n"],
    ["module-hook", 'import { Module } from "node:module";\nexport const load = (p) => new Module(p).load(p);\n'],
    ["module-hook", 'import { Module } from "node:module";\nexport const c = (m, f) => Module.prototype._compile.call(m, "", f);\n'],
  ];

  for (const [index, [expectedKind, source]] of redCases.entries()) {
    const dir = variant(`red-escape-${index}-${expectedKind}`, (root) => writeFileSync(join(root, "src", "escape.mjs"), source));
    const report = compare(dir);
    assert.equal(report.tier, "red", `case #${index} (${expectedKind}) expected red, got ${report.tier}: ${JSON.stringify(report.findings)}`);
    assert.ok(has(report, (f) => f.tier === "red" && f.kind === expectedKind), `case #${index} missing red ${expectedKind}: ${JSON.stringify(report.findings)}`);
  }

  const unchangedVm = variant("red-vm-unchanged", (root) => writeFileSync(join(root, "src", "vm.mjs"), 'import vm from "node:vm";\nexport default vm;\n'));
  const unchangedVmReport = compare(unchangedVm, unchangedVm);
  assert.equal(unchangedVmReport.tier, "red", "node:vm remains red even when already present in previous version");

  const unchangedInspector = variant("red-insp-unchanged", (root) => writeFileSync(join(root, "src", "insp.mjs"), 'import "node:inspector";\n'));
  assert.equal(compare(unchangedInspector, unchangedInspector).tier, "red", "node:inspector remains red even when present in previous version");

  const safeDir = variant("safe-readonly-proto-and-require", (root) => {
    writeFileSync(
      join(root, "src", "safe.mjs"),
      [
        'import { createRequire } from "node:module";',
        'import { defineService } from "@fuyu/plugin-base/services";',
        "const req = createRequire(import.meta.url);",
        "export const has = (obj, k) => Object.prototype.hasOwnProperty.call(obj, k);",
        "export const arr = (x) => Array.prototype.slice.call(x);",
        "export const tag = (x) => Object.prototype.toString.call(x);",
        "export { defineService, req };",
      ].join("\n") + "\n",
    );
  });
  const safeReport = compare(safeDir);
  assert.ok(!has(safeReport, (f) => f.tier === "red"), `safe code unexpectedly red: ${JSON.stringify(safeReport.findings)}`);
});
