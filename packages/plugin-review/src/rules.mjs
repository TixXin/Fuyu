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
export const SENSITIVE_MODULES = Object.freeze({ child_process: "child-process", vm: "vm" });

export const SENSITIVE_MESSAGES = Object.freeze({
  eval: "The market review flags code run from a string (eval, or a string passed to setTimeout) and a maintainer reads it before approving: pass a function instead.",
  "function-constructor": "The market review flags new Function and a maintainer reads it before approving: write the function in the code instead.",
  "home-dir": "The market review flags the user's home and temporary folders: keep the plugin's files in ctx.dataDir, or say in the pull request why it needs them.",
  "native-binding": "The market review flags process.binding and process.dlopen: a plugin cannot load native code.",
  "child-process": "The market review flags running programs (child_process): a maintainer checks what the plugin runs, so say why in the pull request.",
  vm: "The market review flags the vm module: a maintainer checks what code the plugin runs with it.",
  "import-nonliteral": "The market review flags import() of a computed path, since nobody can see what it loads: import a fixed path.",
  "require-nonliteral": "The market review flags require() of a computed path, since nobody can see what it loads: require a fixed path.",
});

export function sensitiveModule(name) {
  return Object.hasOwn(SENSITIVE_MODULES, name) ? SENSITIVE_MODULES[name] : null;
}
