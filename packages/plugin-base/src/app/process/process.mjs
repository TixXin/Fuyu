import { mkdirSync } from "node:fs";
import { isAbsolute, join } from "node:path";
import { pluginId } from "../../host/clients.mjs";
import { noteProgram } from "../../host/access.mjs";
import { dataDirOf } from "../../host/data.mjs";
import { entryOf, installInjectableAccessor } from "../../host/owner.mjs";
import { serviceError } from "../../host/services.mjs";
import { SOURCE } from "../../host/sources.mjs";
import { checkArgs, checkOptions, runProgram } from "./run.mjs";
import { BIN_DIR, BinaryStore } from "./store.mjs";

export const MAX_RUNNING = 4;
export const PRUNE_AFTER_MS = 60_000;
const DETAIL_LENGTH = 120;
const RUNTIME_NAMES = ["python"];

export function argsShape(args) {
  const text = args.map((arg) => (isAbsolute(arg) || /^[A-Za-z]:[\\/]/.test(arg) ? "<path>" : arg)).join(" ");
  return text.length > DETAIL_LENGTH ? `${text.slice(0, DETAIL_LENGTH - 1)}…` : text;
}

const declaredOf = (meta) => meta?.declared ?? {};

export class PluginProcess {
  constructor({ dir, dataRoot, fetchImpl, runtimes = null, platform = process.platform, arch = process.arch, pruneAfterMs = PRUNE_AFTER_MS } = {}) {
    this.dataRoot = dataRoot;
    this.store = new BinaryStore({ root: join(dir, BIN_DIR), fetchImpl, platform, arch });
    this.runtimes = runtimes;
    this.platform = platform;
    this.pruneAfterMs = pruneAfterMs;
    this.running = new Map();
    this.ctx = null;
  }

  install(ctx) {
    this.ctx = ctx;
    const owner = this;
    const unaccess = installInjectableAccessor(ctx, "process", function () {
      const caller = this;
      return Object.freeze({
        run: (name, args, options) => owner.run(caller, name, args, options),
        status: (name) => owner.status(caller, name),
      });
    });
    const offInit = ctx.on("loader/entry-init", (entry) => this.prefetch(entry?.options?.[SOURCE]));
    const timer = this.pruneAfterMs > 0 ? setTimeout(() => this.prune(), this.pruneAfterMs) : null;
    timer?.unref?.();
    return () => {
      clearTimeout(timer);
      offInit();
      void unaccess();
    };
  }

  allowed(meta) {
    if (!meta) return false;
    return meta.source === "builtin" || (meta.declared?.experimental ?? []).includes("process");
  }

  prefetch(meta) {
    if (!this.allowed(meta)) return;
    for (const [name, spec] of Object.entries(declaredOf(meta).binaries ?? {})) this.store.ensure(name, spec).catch(() => {});
    if (declaredOf(meta).runtimes?.python && this.runtimes) this.runtimes.prepare(meta).catch(() => {});
  }

  entries() {
    return [...(this.ctx?.loader?.entries() ?? [])].map((entry) => entry.options?.[SOURCE]).filter(Boolean);
  }

  prune() {
    const keep = this.entries().flatMap((meta) => Object.values(declaredOf(meta).binaries ?? {}).flatMap((spec) => Object.values(spec?.targets ?? {}).map((item) => item?.sha256)));
    return this.store.prune(keep.filter((sha) => typeof sha === "string"));
  }

  lookup(caller, name) {
    const meta = entryOf(caller)?.options?.[SOURCE] ?? null;
    if (!this.allowed(meta)) throw serviceError("experimental-required", 'ctx.process is experimental; add "process" to fuyu.experimental in package.json to use it');
    if (typeof name !== "string") throw serviceError("bad-arguments", "ctx.process needs the name of a declared binary");
    const spec = Object.hasOwn(declaredOf(meta).binaries ?? {}, name) ? declaredOf(meta).binaries[name] : null;
    const runtime = RUNTIME_NAMES.includes(name) && declaredOf(meta).runtimes?.[name] ? declaredOf(meta).runtimes[name] : null;
    if (!spec && !runtime) throw serviceError("binary-undeclared", `${name} is not declared in fuyu.binaries or fuyu.runtimes`, { binary: name });
    return { meta, spec, runtime };
  }

  status(caller, name) {
    const { meta, spec } = this.lookup(caller, name);
    if (spec) return this.store.status(name, spec);
    return this.runtimes ? this.runtimes.status(meta) : { state: "unsupported", reason: "this Fuyu cannot prepare Python yet" };
  }

  async resolve(name, meta, spec) {
    if (spec) return this.store.ensure(name, spec);
    if (!this.runtimes) throw serviceError("binary-unsupported", "this Fuyu cannot prepare Python yet", { binary: name });
    return this.runtimes.prepare(meta);
  }

  async run(caller, name, args, options) {
    const { meta, spec } = this.lookup(caller, name);
    const list = checkArgs(args);
    const settings = checkOptions(options);
    const plugin = pluginId(caller);
    const count = this.running.get(plugin) ?? 0;
    if (count >= MAX_RUNNING) throw serviceError("too-many-processes", `${plugin} already runs ${MAX_RUNNING} programs; wait for one to end`);
    this.running.set(plugin, count + 1);
    const controller = new AbortController();
    const stop = caller.effect(() => () => controller.abort(), "ctx.process.run");
    const forward = () => controller.abort();
    settings.signal?.addEventListener?.("abort", forward);
    if (settings.signal?.aborted) controller.abort();
    try {
      const file = await this.resolve(name, meta, spec).catch((error) => {
        throw serviceError(error?.code ?? "binary-unavailable", error?.message ?? String(error), { binary: name });
      });
      noteProgram(plugin, `${spec ? "bin" : "runtime"}:${name}`, argsShape(list));
      const cwd = settings.cwd ?? dataDirOf(this.dataRoot, plugin);
      if (settings.cwd === undefined) mkdirSync(cwd, { recursive: true });
      return await runProgram(file, list, { ...settings, cwd, signal: controller.signal }, { platform: this.platform });
    } finally {
      settings.signal?.removeEventListener?.("abort", forward);
      const left = (this.running.get(plugin) ?? 1) - 1;
      if (left > 0) this.running.set(plugin, left);
      else this.running.delete(plugin);
      void stop();
    }
  }
}
