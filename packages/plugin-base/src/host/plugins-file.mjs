import { writeFileSync } from "node:fs";
import Include, { ConfigFileError } from "@cordisjs/include";
import { builtinEntries, withBuiltins } from "./builtins.mjs";
import { withSources } from "./sources.mjs";
import { isBlankList, loadSwitches, mergeKnown, readSwitches, reportOf, salvageBlock, sameSwitches, settleSwitches, splitYamlBlocks, withSwitches } from "./switch-recovery.mjs";
import { withTier } from "./tiers.mjs";

const BUILTIN_FILE_KEYS = new Set(["id", "disabled", "config", "disabledServices"]);

function isPlainObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function isLeftoverSwitch(entry) {
  return typeof entry.id === "string" && entry.name === undefined && entry.source === undefined && Object.keys(entry).every((key) => BUILTIN_FILE_KEYS.has(key));
}

function sanitizeEntry(entry, builtinIds, file, warn, skipped) {
  if (!isPlainObject(entry)) {
    const reason = `skipped a non-object entry in ${file}`;
    skipped.push(reason);
    warn(reason);
    return null;
  }
  if (entry.id !== undefined && (typeof entry.id !== "string" || !entry.id.trim())) {
    const reason = `skipped an entry with invalid id ${JSON.stringify(entry.id)} in ${file}`;
    skipped.push(reason);
    warn(reason);
    return null;
  }
  if (entry.group === true) {
    if (!Array.isArray(entry.config)) {
      const reason = `skipped group entry ${entry.id ?? "(unnamed)"} with non-array config in ${file}`;
      skipped.push(reason);
      warn(reason);
      return null;
    }
    const children = [];
    for (const child of entry.config) {
      const clean = sanitizeEntry(child, builtinIds, file, warn, skipped);
      if (clean) children.push(clean);
    }
    return { ...entry, config: children };
  }
  const isBuiltin = typeof entry.id === "string" && builtinIds.has(entry.id);
  const hasName = typeof entry.name === "string" && entry.name.trim().length > 0;
  const hasSource = entry.source !== undefined;
  if (!isBuiltin && !hasSource && !hasName && !isLeftoverSwitch(entry)) {
    const reason = `skipped malformed entry ${entry.id ?? "(unnamed)"} in ${file}`;
    skipped.push(reason);
    warn(reason);
    return null;
  }
  let clean = entry;
  if (clean.trusted !== undefined && typeof clean.trusted !== "boolean") {
    warn(`entry ${clean.id ?? "(unnamed)"} in ${file} has non-boolean trusted; treating as untrusted`);
    clean = { ...clean, trusted: false };
  }
  if (clean.verified !== undefined && typeof clean.verified !== "boolean") {
    warn(`entry ${clean.id ?? "(unnamed)"} in ${file} has non-boolean verified; treating as unverified`);
    clean = { ...clean, verified: false };
  }
  if (clean.disabled !== undefined && typeof clean.disabled !== "boolean") {
    warn(`entry ${clean.id ?? "(unnamed)"} in ${file} has non-boolean disabled; ignoring disabled`);
    const { disabled: _disabled, ...rest } = clean;
    clean = rest;
  }
  return clean;
}

function writeBackup(filename, content) {
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  for (let attempt = 0; attempt < 100; attempt += 1) {
    const suffix = attempt === 0 ? "" : `-${attempt}`;
    const candidate = `${filename}.broken-${stamp}${suffix}`;
    try {
      writeFileSync(candidate, content, { encoding: "utf8", flag: "wx" });
      return candidate;
    } catch (error) {
      if (error?.code === "EEXIST") continue;
      return null;
    }
  }
  return null;
}

export default class PluginsFile extends Include {
  constructor(ctx, config) {
    super(ctx, config);
    this.configError = null;
    this._configUnwritable = false;
    this._corrupt = false;
    this._watchingFreshRead = false;
    this._prevReadCache = undefined;
    this._pendingRecovery = null;
    this._readQueue = Promise.resolve();
    this._blockSkip = null;
    this._brokenRaw = null;
    this._brokenBackup = null;
    this._salvaged = [];
    this._remembered = null;
    this._ruling = null;
    this._report = null;
    this._follow = null;
    const apply = this.root.update.bind(this.root);
    const warn = (text) => this.warn("%s", text);
    const context = { dir: this.config.dir, appVersion: this.config.appVersion ?? undefined };
    this.root.update = (entries) => {
      const tier = this.config.tier ?? "all";
      const onlyPlugin = this.config.onlyPlugin ?? null;
      const tierOpts = { enableWorkerPool: this.config.enableWorkerPool !== false, ...(this.config.mainHostOfficialAllowlist !== undefined ? { mainHostOfficialAllowlist: this.config.mainHostOfficialAllowlist } : {}) };
      const builtins = builtinEntries(this.config.builtins);
      const builtinIds = new Set(builtins.map((entry) => entry.id));
      const fieldSkipped = [];
      const sanitized = Array.isArray(entries)
        ? entries.map((entry) => sanitizeEntry(entry, builtinIds, this.filename, warn, fieldSkipped)).filter(Boolean)
        : [];
      if (!this._corrupt) {
        const blockCount = this._blockSkip?.skipped ?? 0;
        const messages = [...(this._blockSkip?.messages ?? []), ...fieldSkipped];
        const total = blockCount + fieldSkipped.length;
        if (total > 0) {
          this._configUnwritable = true;
          this._setConfigError({
            kind: "partial",
            file: this.filename,
            message: messages.join("; "),
            backup: null,
            skipped: total,
          });
        } else {
          this._configUnwritable = false;
          this._brokenRaw = null;
          this._brokenBackup = null;
          this._setConfigError(null);
        }
      }
      const base = withBuiltins(this._settle(entries, sanitized, fieldSkipped.length, builtinIds), builtins, warn);
      if (tier === "main") return apply(withTier(withSources(base, context), tier, onlyPlugin, tierOpts));
      return apply(withSources(withTier(base, tier, onlyPlugin, tierOpts), context));
    };
  }

  _settle(entries, sanitized, skipped, builtinIds) {
    const content = this._blockSkip?.content ?? this.cache?.content ?? "";
    const corrupt = this._corrupt && !isBlankList(content);
    const broken = corrupt || this._blockSkip ? this._salvaged : [];
    const reading = readSwitches({ entries: this._corrupt ? [] : entries, broken, corrupt, skipped, builtinIds });
    const plain = reading.intact && Object.values(reading.found).every((item) => item.enabled !== null);
    const known = plain ? {} : mergeKnown(this._remembered, loadSwitches(this.config.dir ?? "."));
    const settled = settleSwitches(this.config.builtins ?? [], reading, known);
    if (plain) this._remembered = settled;
    const ruled = !reading.intact && this._ruling?.content === content ? this._ruling.switches : settled;
    this._report = builtinIds.size > 0 ? { ...reportOf(content, reading), settled: ruled } : null;
    void this._tell();
    return plain ? sanitized : withSwitches(sanitized, ruled);
  }

  followWith(follow) {
    this._follow = follow;
    return this._tell();
  }

  async _tell() {
    if (!this._follow || !this._report) return;
    const { settled, ...report } = this._report;
    const answer = await this._follow(report);
    if (!answer || answer.stale || report.intact || this._report?.content !== report.content || sameSwitches(answer.switches, settled)) return;
    this._ruling = { content: report.content, switches: answer.switches };
    this._scheduleApply();
  }

  _scheduleApply() {
    if (this._pendingRecovery) {
      this._blockSkip = this._pendingRecovery;
      this._pendingRecovery = null;
      this._corrupt = false;
      this._configUnwritable = true;
      this._brokenRaw = null;
      this._brokenBackup = null;
    } else if (this._watchingFreshRead && this.cache !== this._prevReadCache) {
      this._watchingFreshRead = false;
      this._corrupt = false;
      this._blockSkip = null;
    }
    return super._scheduleApply();
  }

  _setConfigError(next) {
    const prev = JSON.stringify(this.configError);
    const curr = JSON.stringify(next);
    this.configError = next;
    if (prev !== curr) this.ctx.emit("internal/status");
  }

  _canBackup() {
    const tier = this.config.tier ?? "all";
    return tier === "all" || tier === "main";
  }

  async _readThroughSuper(filteredText, rawContent, nextBlockSkip) {
    const fs = this.ctx.std.fs;
    const targetHref = this.url.href;
    const originalFile = fs.file.bind(fs);
    const prevCache = this.cache;
    this.cache = undefined;
    this._pendingRecovery = nextBlockSkip;
    fs.file = (url, ...rest) => {
      if (String(url) === targetHref) {
        return { text: async () => filteredText };
      }
      return originalFile(url, ...rest);
    };
    try {
      await super._read();
      if (this.cache) this.cache.content = rawContent;
    } catch (error) {
      this.cache = prevCache;
      throw error;
    } finally {
      this._pendingRecovery = null;
      fs.file = originalFile;
    }
  }

  async _probeYamlText(text) {
    const fs = this.ctx.std.fs;
    const targetHref = this.url.href;
    const originalFile = fs.file.bind(fs);
    const prevCache = this.cache;
    const prevAnonymous = this.anonymous;
    const prevDirtyWrite = this.dirtyWrite;
    const prevApply = this._scheduleApply;
    this.cache = undefined;
    this.anonymous = new Map();
    this._scheduleApply = () => {};
    fs.file = (url, ...rest) => (String(url) === targetHref ? { text: async () => text } : originalFile(url, ...rest));
    try {
      await super._read();
      return null;
    } catch (error) {
      return error;
    } finally {
      fs.file = originalFile;
      this.cache = prevCache;
      this.anonymous = prevAnonymous;
      this.dirtyWrite = prevDirtyWrite;
      this._scheduleApply = prevApply;
    }
  }

  async _recoverYamlEntries(rawContent) {
    this._salvaged = [];
    const parsed = splitYamlBlocks(rawContent);
    if (!parsed) return null;
    const { preamble, blocks } = parsed;
    const salvaged = [];
    const kept = [];
    const messages = [];
    let sawParseError = false;
    for (const block of blocks) {
      const error = await this._probeYamlText(block.lines.join("\n"));
      if (!error) {
        kept.push(block);
        continue;
      }
      salvaged.push(salvageBlock(block.lines));
      if (error instanceof ConfigFileError && error.stage === "parse") sawParseError = true;
      const issue = error instanceof ConfigFileError && error.issues?.[0]?.message ? error.issues[0].message : String(error?.message ?? error);
      const reason = `skipped broken entry at line ${block.startLine} in ${this.filename}: ${issue}`;
      messages.push(reason);
      this.warn("%s", reason);
    }
    this._salvaged = messages.length > 0 ? salvaged : blocks.map((block) => salvageBlock(block.lines));
    if (messages.length === 0) return null;
    if (kept.length === 0 && sawParseError) return null;
    const filtered = kept.length > 0 ? [...preamble, ...kept.flatMap((block) => block.lines)].join("\n") : "[]\n";
    const nextBlockSkip = { skipped: messages.length, messages, content: rawContent };
    try {
      await this._readThroughSuper(filtered, rawContent, nextBlockSkip);
      return nextBlockSkip;
    } catch {
      return null;
    }
  }

  async _recoverJsonEntries(rawContent, initialError) {
    if (initialError?.stage !== "validate") return null;
    let parsed;
    try {
      parsed = JSON.parse(rawContent);
    } catch {
      return null;
    }
    if (!Array.isArray(parsed)) return null;
    const valid = [];
    const messages = [];
    for (let i = 0; i < parsed.length; i += 1) {
      if (isPlainObject(parsed[i])) {
        valid.push(parsed[i]);
      } else {
        const reason = `skipped non-object entry #${i + 1} in ${this.filename}`;
        messages.push(reason);
        this.warn("%s", reason);
      }
    }
    if (messages.length === 0) return null;
    const nextBlockSkip = { skipped: messages.length, messages, content: rawContent };
    try {
      await this._readThroughSuper(JSON.stringify(valid), rawContent, nextBlockSkip);
      return nextBlockSkip;
    } catch {
      return null;
    }
  }

  _fallbackCorrupt(error, rawContent) {
    let backup = null;
    if (typeof rawContent === "string" && this._canBackup()) {
      if (rawContent === this._brokenRaw && this._brokenBackup) {
        backup = this._brokenBackup;
      } else {
        backup = writeBackup(this.filename, rawContent);
        this._brokenRaw = rawContent;
        this._brokenBackup = backup;
      }
    }
    const detail = String(error?.message ?? error);
    const backupNote = backup ? `; original saved to ${backup}` : "";
    this.ctx.logger.error("could not parse %s, loading built-in plugins with defaults%s: %s", this.filename, backupNote, detail);
    this._corrupt = true;
    this._blockSkip = null;
    this._configUnwritable = true;
    this._setConfigError({
      kind: "corrupt",
      file: this.filename,
      message: detail,
      backup,
      skipped: 0,
    });
    this.cache = { content: rawContent ?? "", data: [] };
    this._scheduleApply();
  }

  _read() {
    const run = () => this._doRead();
    const next = this._readQueue.then(run, run);
    this._readQueue = next.catch(() => {});
    return next;
  }

  async _doRead() {
    this._prevReadCache = this.cache;
    this._watchingFreshRead = true;
    try {
      await super._read();
      return;
    } catch (error) {
      this._watchingFreshRead = false;
      if (error instanceof ConfigFileError && error.stage === "read" && error.cause?.code === "NotFound") {
        throw error;
      }
      let rawContent = null;
      try {
        rawContent = await this.ctx.std.fs.file(this.url).text();
      } catch {
        rawContent = null;
      }
      if (rawContent !== null && rawContent === this.cache?.content && this.configError) return;
      if (rawContent !== null) {
        const recovered =
          this.type === "application/yaml"
            ? await this._recoverYamlEntries(rawContent)
            : await this._recoverJsonEntries(rawContent, error);
        if (recovered) return;
      }
      this._fallbackCorrupt(error, rawContent);
    } finally {
      this._watchingFreshRead = false;
      this._prevReadCache = undefined;
    }
  }

  async _write() {
    if (this._applyTask) await this._applyTask;
    if (this._configUnwritable) {
      this.warn("refusing to overwrite %s while it has parse or entry errors", this.filename);
      return;
    }
    return super._write();
  }

  async reapply(onlyPlugin) {
    if (onlyPlugin !== undefined) this.config.onlyPlugin = onlyPlugin;
    this.cache = undefined;
    await this.refresh();
  }
}
