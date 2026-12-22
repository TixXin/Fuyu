import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { EXPERIMENTAL_MODULES, EXPERIMENTAL_SERVICES, EXTENSION_POINTS, CTX_MEMBERS, HOST_EXPORTS, HOST_SLOTS, INTERFACES, SHARED_MODULES, SLOTS } from "@fuyu/plugin-base/protocol";
import * as baseEntry from "@fuyu/plugin-base";
import * as baseServices from "@fuyu/plugin-base/services";
import * as baseUi from "../../../packages/plugin-base/src/client/ui.mjs";
import { APP_ENGINE } from "../../../packages/plugin-manifest/src/app/engines.mjs";
import { compareVersions, isValidVersion, minVersion } from "../../../packages/plugin-manifest/src/index.mjs";
import * as services from "@fuyu/plugin-services";

const SERVICE_TYPES = fileURLToPath(new URL("../../../packages/plugin-services/src/services/", import.meta.url));
const REFERENCE = fileURLToPath(new URL("../../../docs/plugins/services-and-slots.md", import.meta.url));
const UI_TYPES = fileURLToPath(new URL("../../../packages/plugin-base/src/client/ui.d.mts", import.meta.url));
const CHANGELOG = fileURLToPath(new URL("../../../docs/plugins/changelog.md", import.meta.url));
const TEMPLATE = fileURLToPath(new URL("../../../packages/create-plugin/template/AGENTS.md", import.meta.url));
const FIRST = minVersion(APP_ENGINE);
const ofKind = (kind) => Object.keys(INTERFACES).filter((name) => INTERFACES[name].kind === kind).sort();

test("the interface table names every service, slot, ctx member and extension point, under its own kind", () => {
  assert.deepEqual(ofKind("service"), [...services.SERVICES, ...services.EXPERIMENTAL_SERVICES].sort());
  assert.deepEqual(ofKind("slot"), [...Object.keys(SLOTS), ...HOST_SLOTS].sort());
  assert.deepEqual(ofKind("ctx"), [...CTX_MEMBERS].sort());
  assert.deepEqual(ofKind("seam"), [...EXTENSION_POINTS].sort());
  for (const name of ofKind("module")) assert.ok(Object.hasOwn(SHARED_MODULES, INTERFACES[name].module), name);
  assert.deepEqual(Object.keys(INTERFACES).sort(), [...ofKind("service"), ...ofKind("slot"), ...ofKind("ctx"), ...ofKind("seam"), ...ofKind("module"), ...ofKind("feature")].sort());
});

test("every since is a Fuyu version no older than the first that runs plugins, and deprecations point at real interfaces", () => {
  for (const [name, item] of Object.entries(INTERFACES)) {
    assert.ok(isValidVersion(item.since), `${name}: ${item.since}`);
    assert.ok(compareVersions(item.since, FIRST) >= 0, `${name} says ${item.since}, before ${FIRST}, where a template plugin first runs`);
    if (item.deprecated) {
      assert.ok(isValidVersion(item.deprecated.since) && compareVersions(item.deprecated.since, item.since) >= 0, name);
      if (item.deprecated.use) assert.ok(Object.hasOwn(INTERFACES, item.deprecated.use), `${name} points at ${item.deprecated.use}`);
    }
  }
});

test("the experimental lists the host enforces are the table's experimental entries", () => {
  assert.deepEqual([...EXPERIMENTAL_SERVICES].sort(), ofKind("service").filter((name) => INTERFACES[name].experimental === true));
  assert.deepEqual(EXPERIMENTAL_MODULES, Object.fromEntries(ofKind("module").filter((name) => INTERFACES[name].experimental === true).map((name) => [INTERFACES[name].module, name])));
  for (const slot of Object.keys(SLOTS)) assert.equal(SLOTS[slot].experimental === true, INTERFACES[slot].experimental === true, slot);
});

function jsdocTags(file) {
  const source = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true);
  const found = {};
  for (const statement of source.statements) {
    const declarations = ts.isVariableStatement(statement) ? statement.declarationList.declarations : ts.isFunctionDeclaration(statement) ? [statement] : [];
    if (declarations.length === 0 || !statement.modifiers?.some((modifier) => modifier.kind === ts.SyntaxKind.ExportKeyword)) continue;
    const tags = ts.getJSDocTags(declarations[0]);
    const text = (tag) => ts.getTextOfJSDocComment(tag.comment)?.trim() ?? "";
    for (const declaration of declarations) {
      found[declaration.name.getText(source)] = {
        since: tags.filter((tag) => tag.tagName.text === "since").map(text),
        deprecated: tags.filter((tag) => tag.tagName.text === "deprecated").map(text),
      };
    }
  }
  return found;
}

test("each service's type declaration says @since and @deprecated as the table does", () => {
  const declared = Object.assign({}, ...readdirSync(SERVICE_TYPES).filter((file) => file.endsWith(".d.mts")).map((file) => jsdocTags(`${SERVICE_TYPES}${file}`)));
  const definitions = Object.entries(services).filter(([, value]) => services.isServiceDefinition(value));
  assert.equal(definitions.length, ofKind("service").length);
  for (const [exported, definition] of definitions) {
    const item = INTERFACES[definition.name];
    const tags = declared[exported];
    assert.ok(tags, `${exported} has no declaration in src/services/*.d.mts`);
    assert.deepEqual(tags.since, [item.since], `${exported} (${definition.name})`);
    if (item.deprecated) {
      assert.equal(tags.deprecated.length, 1, `${exported} needs @deprecated`);
      if (item.deprecated.use) assert.ok(tags.deprecated[0].includes(item.deprecated.use), `${exported}: @deprecated should name ${item.deprecated.use}`);
    } else assert.deepEqual(tags.deprecated, [], `${exported} is not deprecated in the table`);
  }
});

test("the reference page lists every interface newer than the first Fuyu with plugins, under the version the table gives", () => {
  const page = readFileSync(REFERENCE, "utf8").replaceAll("\r\n", "\n");
  const section = page.slice(page.indexOf("## 各接口从哪版浮屿开始有"));
  const byModule = Object.fromEntries(ofKind("module").map((name) => [INTERFACES[name].module, name]));
  const listed = {};
  for (const row of section.split("\n").filter((line) => /^\| \d+\.\d+\.\d+/.test(line))) {
    const [version, ...cells] = row.split("|").slice(1, -1).map((cell) => cell.trim());
    for (const [, token] of cells.join(" ").matchAll(/`([^`]+)`/g)) {
      const name = byModule[token] ?? token;
      if (Object.hasOwn(INTERFACES, name)) listed[name] = version;
    }
  }
  const expected = Object.fromEntries(Object.entries(INTERFACES).filter(([, item]) => item.since !== FIRST).map(([name, item]) => [name, item.since]));
  assert.deepEqual(listed, expected);
});

test("HOST_EXPORTS records the since version of every runtime export of host and UI shared modules", () => {
  const modules = [
    ["@fuyu/plugin-base", Object.keys(baseEntry)],
    ["fuyu-plugin", Object.keys(baseEntry)],
    ["@fuyu/plugin-base/services", Object.keys(baseServices)],
    ["fuyu-plugin/ui", Object.keys(baseUi)],
  ];
  for (const [specifier, exported] of modules) {
    const table = HOST_EXPORTS[specifier];
    assert.ok(table, `HOST_EXPORTS missing ${specifier}`);
    assert.deepEqual(Object.keys(table).sort(), [...exported].sort(), specifier);
    for (const [name, since] of Object.entries(table)) {
      assert.ok(isValidVersion(since), `${specifier}#${name}: ${since}`);
      assert.ok(compareVersions(since, FIRST) >= 0, `${specifier}#${name}: ${since} before ${FIRST}`);
    }
  }
});

test("the kit's types and documents give each newer component the version the table gives", () => {
  const table = HOST_EXPORTS["fuyu-plugin/ui"];
  const module = INTERFACES["ui/v1"].since;
  const declared = jsdocTags(UI_TYPES);
  for (const name of baseUi.UI_COMPONENTS.filter((item) => compareVersions(table[item], module) > 0)) {
    assert.deepEqual((declared[name] ?? declared[`use${name}`])?.since, [table[name]], name);
  }
  const blocksOf = (file) => readFileSync(file, "utf8").replaceAll("\r\n", "\n").split(/\n(?=\n|[-|#])/).filter((block) => block.includes("`Surface`"));
  const versionsIn = (blocks) => blocks.flatMap((block) => block.match(/\d+\.\d+\.\d+(?:-beta\.\d+)?/g) ?? []);
  for (const file of [REFERENCE, TEMPLATE]) assert.ok(versionsIn(blocksOf(file)).includes(table.Surface), file);
  assert.deepEqual(versionsIn(blocksOf(CHANGELOG).slice(-1)), [table.Surface], CHANGELOG);
});
