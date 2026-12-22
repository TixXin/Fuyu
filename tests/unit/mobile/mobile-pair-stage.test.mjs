import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import vm from "node:vm";
import ts from "typescript";

const jsx = (type, props) => ({ type, props });

function load(file, overrides) {
  const source = path.resolve(file);
  const { outputText } = ts.transpileModule(readFileSync(source, "utf8"), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
    fileName: source,
  });
  const anyName = () => new Proxy({}, { get: (_, name) => (name === "__esModule" ? true : String(name)) });
  const exportsObj = {};
  vm.runInNewContext(outputText, {
    require: (specifier) => (specifier === "react/jsx-runtime" ? { jsx, jsxs: jsx, Fragment: "Fragment" } : (overrides[specifier.split("/").at(-1)] ?? anyName())),
    module: { exports: exportsObj },
    exports: exportsObj,
  });
  return exportsObj;
}

const styles = { create: (sheet) => sheet };

function renderHome(props) {
  const stage = load("src/mobile/src/ui/home/PairStage.tsx", { "react-native": { StyleSheet: styles, Text: "Text", View: "View", Easing: {}, Animated: {} } });
  const home = load("src/mobile/src/ui/home/EmptyHome.tsx", {
    react: { useState: (value) => [value, () => {}] },
    "react-native": { StyleSheet: { ...styles, hairlineWidth: 1 }, View: "View" },
    "react-native-safe-area-context": { useSafeAreaInsets: () => ({ top: 0, bottom: 0 }) },
    "useText.ts": { useText: () => (key) => key },
    "useTheme.ts": { useTheme: () => ({}) },
    "layout.ts": { useLayoutMetrics: () => ({ narrow: false }) },
    "useModalFocus.ts": { useFocusTarget: () => null },
    "useScreenGuard.ts": { useScreenGuard: () => {} },
    "PairStage.tsx": stage,
  });
  return { tree: home.EmptyHome({ phase: "found", choices: [{ key: "a", name: "PC" }], ...props }), stage };
}

function pathTo(node, match, trail = []) {
  if (Array.isArray(node)) {
    for (const child of node) {
      const found = pathTo(child, match, trail);
      if (found) return found;
    }
    return null;
  }
  if (!node || typeof node !== "object") return null;
  if (match(node)) return [...trail, node];
  return pathTo(node.props?.children, match, [...trail, node]);
}

const floating = (node) => Object.assign({}, ...[node.props.style].flat(Infinity).filter(Boolean)).position === "absolute";

for (const [name, props] of [
  ["the check code", { checkCode: "264528" }],
  ["the reason pairing failed", { notice: "rejected" }],
]) {
  test(`${name} is stacked with the computer card instead of being covered by it`, () => {
    const { tree, stage } = renderHome(props);
    const host = pathTo(tree, (node) => node.type === stage.PairStage).at(-1);
    const rendered = stage.PairStage(host.props);
    const caption = pathTo(rendered, (node) => node.type === stage.StageCaption);
    const card = pathTo(rendered, (node) => node.type === "FoundComputers");

    assert.ok(caption && card, "both the status line and the computer card are rendered");
    assert.equal(caption.findLast(floating), card.findLast(floating));
  });
}
