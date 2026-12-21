export const TIMERS = Object.freeze(["setTimeout", "setInterval", "setImmediate"]);
export const GLOBAL_OBJECTS = Object.freeze(["window", "globalThis", "self"]);

const members = (list) => Object.freeze(list.map((entry) => Object.freeze(entry)));

export const CLEANUP_RULES = Object.freeze({
  "no-unmanaged-timer": Object.freeze({
    globals: TIMERS,
    members: members(GLOBAL_OBJECTS.flatMap((object) => TIMERS.map((property) => ({ object, property })))),
    message: "Use ctx.setTimeout, ctx.setInterval or ctx.sleep in the host part: they stop with the plugin. Windows get updates from the host with ctx.host.on.",
  }),
  "no-unmanaged-listener": Object.freeze({
    globals: Object.freeze(["addEventListener"]),
    members: members([{ property: "addEventListener" }]),
    message: "Listeners added with addEventListener outlive the plugin. Use ctx.host.on, a service's on(), or React's onClick and friends.",
  }),
  "no-injected-style": Object.freeze({
    members: members([{ object: "document", property: "head" }, { property: "adoptedStyleSheets" }, { property: "insertRule" }]),
    createElement: Object.freeze(["style", "link"]),
    constructors: Object.freeze(["CSSStyleSheet"]),
    message: 'Import a .css file instead (import "./styles.css"): the build adds it while the plugin runs and takes it out when it stops.',
  }),
});

export const SENSITIVE_CALLS = Object.freeze({
  eval: Object.freeze({ names: Object.freeze(["eval"]), member: true, indirect: true }),
  "function-constructor": Object.freeze({ names: Object.freeze(["Function"]), member: false, indirect: false }),
  "home-dir": Object.freeze({ names: Object.freeze(["homedir", "tmpdir", "userInfo"]), member: true, indirect: false }),
});
export const STRING_CODE_CALLS = TIMERS;
export const PROCESS_INTERNALS = Object.freeze(["binding", "_linkedBinding", "dlopen"]);
export const HOME_ENV = Object.freeze(["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA", "TEMP", "TMP", "TMPDIR"]);
export const HOME_ENV_PREFIXES = Object.freeze(["XDG_"]);
export const SENSITIVE_MODULES = Object.freeze({ child_process: "child-process", vm: "vm", inspector: "inspector", worker_threads: "worker-threads" });

export const SENSITIVE_MESSAGES = Object.freeze({
  eval: "The market review flags code run from a string (eval, or a string passed to setTimeout) and a maintainer reads it before approving: pass a function instead.",
  "function-constructor": "The market review flags new Function and a maintainer reads it before approving: write the function in the code instead.",
  "home-dir": "The market review flags the user's home and temporary folders: keep the plugin's files in ctx.dataDir, or say in the pull request why it needs them.",
  "native-binding": "The market review rejects process.binding, process._linkedBinding and process.dlopen (red): a plugin cannot load native or internal bindings.",
  "child-process": "The market review flags running programs (child_process): a maintainer checks what the plugin runs, so say why in the pull request.",
  vm: "The market review rejects the node:vm module (red): run plugin logic directly instead of creating VM contexts.",
  inspector: "The market review rejects node:inspector and connectToMainThread (red): plugins cannot attach to V8 inspector sessions.",
  "worker-threads": "The market review rejects node:worker_threads, new Worker and postMessageToThread (red): a plugin cannot start its own threads or talk to other threads; the host runs it in its worker.",
  "import-nonliteral": "The market review flags import() of a computed path, since nobody can see what it loads: import a fixed path.",
  "require-nonliteral": "The market review flags require() of a computed path, since nobody can see what it loads: require a fixed path.",
});

export const REDLINE_SENSITIVE_KINDS = Object.freeze(
  new Set([
    "ctx-rust",
    "vm",
    "inspector",
    "worker-threads",
    "native-binding",
    "builtin-prototype-mutation",
    "host-internal-module",
    "module-hook",
    "create-require-spoof",
  ]),
);

export const SENSITIVE_LABELS = Object.freeze({
  "child-process": "运行程序（child_process）",
  vm: "使用 node:vm 模块（市场禁止）",
  inspector: "访问 node:inspector 调试器或 connectToMainThread 主线程通道（市场禁止）",
  eval: "eval 或把字符串当代码执行",
  "function-constructor": "new Function",
  "worker-threads": "使用 node:worker_threads、new Worker 或 postMessageToThread 自开线程（市场禁止）",
  "native-binding": "调用 process.binding / _linkedBinding / dlopen 原生绑定（市场禁止）",
  "import-nonliteral": "非字面量的动态 import()",
  "require-nonliteral": "非字面量的 require()",
  "home-dir": "用户主目录、临时目录或系统环境变量里的路径",
  "absolute-path": "绝对路径",
  "parent-path": "带 .. 的路径",
  "app-data": "浮屿或别的插件的数据目录",
  "dynamic-url": "运行时拼出来的网址",
  "ctx-rust": "插件代码直接访问内核专用 ctx.rust 桥接（市场与普通插件一律禁止）",
  "builtin-prototype-mutation": "篡改 JavaScript 内置对象原型（WeakMap.prototype / Object.prototype 等）",
  "host-internal-module": "导入宿主内部模块路径或非本地协议模块（data: / blob: / http(s):）",
  "module-hook": "注册或篡改 Node 模块加载钩子（module.registerHooks / module.register / Module._load / new Module().load / Module.prototype._compile）",
  "create-require-spoof": "使用非当前模块地址调用或转存 createRequire 伪造解析路径",
});

export function sensitiveModule(name) {
  return Object.hasOwn(SENSITIVE_MODULES, name) ? SENSITIVE_MODULES[name] : null;
}
