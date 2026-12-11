import { createHash } from "node:crypto";

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

export function companionFacts(fuyu) {
  const binaries = {};
  for (const [name, spec] of Object.entries(isObject(fuyu?.binaries) ? fuyu.binaries : {})) {
    if (!isObject(spec)) continue;
    const targets = {};
    for (const [target, item] of Object.entries(isObject(spec.targets) ? spec.targets : {})) {
      if (isObject(item)) targets[target] = { file: String(item.file ?? ""), sha256: String(item.sha256 ?? ""), ...(item.path ? { path: String(item.path) } : {}) };
    }
    binaries[name] = { source: String(spec.source ?? ""), license: String(spec.license ?? ""), targets };
  }
  const python = isObject(fuyu?.runtimes) && isObject(fuyu.runtimes.python) ? fuyu.runtimes.python : null;
  const runtimes = python ? { python: { version: String(python.version ?? ""), ...(python.requirements ? { requirements: String(python.requirements) } : {}) } } : {};
  return { binaries, runtimes };
}

const sameTarget = (a, b) => a && b && a.file === b.file && a.sha256 === b.sha256 && (a.path ?? null) === (b.path ?? null);

function fileDigest(tree, path) {
  const text = path ? tree?.files?.get(path)?.text : null;
  return typeof text === "string" ? createHash("sha256").update(text.replace(/\r\n/g, "\n")).digest("hex") : null;
}

function describe(name, spec) {
  const targets = Object.entries(spec.targets).map(([target, item]) => `${target} ${item.file}${item.path ? `#${item.path}` : ""} ${item.sha256.slice(0, 12)}`);
  return `${name}（${spec.license}，${spec.source}）：${targets.join("；")}`;
}

export function companionChecks(base, next, add) {
  const before = base.facts.companions ?? { binaries: {}, runtimes: {} };
  const after = next.facts.companions ?? { binaries: {}, runtimes: {} };
  for (const [name, spec] of Object.entries(after.binaries)) {
    const old = before.binaries[name];
    if (!old) {
      add("yellow", "manifest", "fuyu.binaries 新增的伴生程序：核对来源证明和构建它的工作流", { file: "package.json", detail: describe(name, spec) });
      continue;
    }
    const changed = Object.keys(spec.targets).filter((target) => !sameTarget(old.targets[target], spec.targets[target]));
    if (old.source !== spec.source || old.license !== spec.license || changed.length) {
      add("yellow", "manifest", "fuyu.binaries 的伴生程序换了来源、许可证或某个平台的文件", { file: "package.json", detail: `${describe(name, spec)}${changed.length ? `；变了的平台 ${changed.join("、")}` : ""}` });
    }
  }
  const removed = Object.keys(before.binaries).filter((name) => !after.binaries[name]);
  if (removed.length) add("info", "manifest", "fuyu.binaries 删掉的伴生程序", { file: "package.json", detail: removed.join(", ") });
  const python = after.runtimes.python;
  if (python && !before.runtimes.python) {
    add("yellow", "manifest", "声明了 Python 运行时：读插件自带的 Python 代码和锁定的依赖", { file: "package.json", detail: `python ${python.version}${python.requirements ? `，${python.requirements}` : ""}` });
  } else if (python && fileDigest(base.tree, before.runtimes.python.requirements) !== fileDigest(next.tree, python.requirements)) {
    add("yellow", "manifest", "Python 依赖变了", { file: python.requirements ?? "package.json", detail: python.requirements ?? "requirements" });
  }
}

export function companionSummary(facts) {
  const companions = facts.companions ?? { binaries: {}, runtimes: {} };
  return {
    binaries: Object.entries(companions.binaries).map(([name, spec]) => ({ name, source: spec.source, license: spec.license, targets: spec.targets })),
    runtimes: companions.runtimes,
  };
}
