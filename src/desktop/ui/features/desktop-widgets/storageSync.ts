import { DESKTOP_WIDGETS_SAVE_DEBOUNCE_MS } from "./constants.ts";
import { normalizeDesktopWidgetsSettings, parseDesktopWidgetsSettings } from "./model.ts";
import { assertUserDesktopWidgetsSize, rebaseDesktopWidgetsSettings } from "./storageRebase.ts";
import type { DesktopWidgetsSettings } from "./types.ts";

export type HostSettingsSnapshot = {
  raw: string | null;
  version: number;
  source?: string | null;
};

export type HostSaveResult = {
  saved: boolean;
  conflict: boolean;
  raw: string | null;
  version: number;
};

export type StorageSyncOptions = {
  sourceId: string;
  debounceMs?: number;
  hasHost: () => boolean;
  readLocal: () => string | null;
  writeLocal: (raw: string) => void;
  loadHost: () => Promise<HostSettingsSnapshot | string | null>;
  saveHost: (
    raw: string,
    options: { expectedVersion: number | null; before: string | null; source: string },
  ) => Promise<HostSaveResult | string | null>;
  onChange: (settings: DesktopWidgetsSettings) => void;
  onError: (kind: "quota" | "size" | "conflict" | "save-failed", error: unknown) => void;
  setTimer?: (callback: () => void, ms: number) => ReturnType<typeof setTimeout>;
  clearTimer?: (id: ReturnType<typeof setTimeout>) => void;
};

const MAX_CONFLICT_REBASE_ATTEMPTS = 4;

function parseIncomingPayload(payload: HostSettingsSnapshot | string | null): HostSettingsSnapshot | null {
  if (payload === null || payload === undefined) return null;
  if (typeof payload === "string") {
    return { raw: payload.trim() === "" ? null : payload, version: 0, source: null };
  }
  if (typeof payload === "object") {
    return {
      raw: typeof payload.raw === "string" && payload.raw.trim() !== "" ? payload.raw : null,
      version: typeof payload.version === "number" && Number.isFinite(payload.version) ? payload.version : 0,
      source: typeof payload.source === "string" ? payload.source : null,
    };
  }
  return null;
}

function parseSaveResult(result: HostSaveResult | string | null): HostSaveResult | null {
  if (result === null || result === undefined) return null;
  if (typeof result === "string") {
    return { saved: true, conflict: false, raw: result, version: 0 };
  }
  if (typeof result === "object" && typeof result.saved === "boolean") {
    return {
      saved: result.saved,
      conflict: result.conflict === true,
      raw: typeof result.raw === "string" ? result.raw : null,
      version: typeof result.version === "number" && Number.isFinite(result.version) ? result.version : 0,
    };
  }
  return null;
}

export function createDesktopWidgetsStorageSync(options: StorageSyncOptions) {
  const debounceMs = options.debounceMs ?? DESKTOP_WIDGETS_SAVE_DEBOUNCE_MS;
  const setTimer = options.setTimer ?? ((cb, ms) => globalThis.setTimeout(cb, ms));
  const clearTimer = options.clearTimer ?? ((id) => globalThis.clearTimeout(id));

  let knownVersion = 0;
  let hostSynced = false;
  let lastConfirmedRaw: string | null = null;
  let editBaseRaw: string | null = null;
  let editBaseVersion: number | null = null;
  let memoryRaw: string | null = null;
  let localQuotaFailed = false;
  let pendingRaw: string | null = null;
  let inFlight = false;
  let skippedExternalVersion = 0;
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  const mirrorLocal = (raw: string): boolean => {
    try {
      if (options.readLocal() !== raw) options.writeLocal(raw);
      localQuotaFailed = false;
      memoryRaw = null;
      return true;
    } catch (error) {
      localQuotaFailed = true;
      memoryRaw = raw;
      options.onError("quota", error);
      return false;
    }
  };

  const resetEditBaseline = (): void => {
    editBaseRaw = null;
    editBaseVersion = null;
  };

  const applyAuthoritative = (raw: string | null, version: number): void => {
    if (version > knownVersion) knownVersion = version;
    if (version >= skippedExternalVersion) skippedExternalVersion = 0;
    lastConfirmedRaw = raw;
    if (raw === null) return;
    mirrorLocal(raw);
    options.onChange(parseDesktopWidgetsSettings(raw));
  };

  const reconcileSkippedExternal = async (): Promise<void> => {
    if (inFlight || !options.hasHost() || skippedExternalVersion <= knownVersion) return;
    const targetVersion = skippedExternalVersion;
    try {
      const snapshot = parseIncomingPayload(await options.loadHost());
      if (!snapshot || snapshot.raw === null) return;
      if (skippedExternalVersion <= targetVersion) skippedExternalVersion = 0;
      if (inFlight) {
        if (snapshot.version > skippedExternalVersion) skippedExternalVersion = snapshot.version;
        return;
      }
      if (snapshot.version > 0 && snapshot.version <= knownVersion) return;
      hostSynced = true;
      if (pendingRaw !== null) {
        const baseForRebase = editBaseRaw ?? lastConfirmedRaw;
        const merged = rebaseDesktopWidgetsSettings(baseForRebase, pendingRaw, snapshot.raw);
        const mergedRaw = JSON.stringify(merged);
        if (snapshot.version > knownVersion) knownVersion = snapshot.version;
        lastConfirmedRaw = snapshot.raw;
        editBaseRaw = snapshot.raw;
        editBaseVersion = knownVersion;
        pendingRaw = mergedRaw;
        mirrorLocal(mergedRaw);
        options.onChange(merged);
        return;
      }
      applyAuthoritative(snapshot.raw, snapshot.version);
    } catch (error) {
      options.onError("save-failed", error);
    }
  };

  const revertToAuthoritative = async (): Promise<void> => {
    if (options.hasHost()) {
      try {
        const snapshot = parseIncomingPayload(await options.loadHost());
        if (snapshot && snapshot.raw !== null) {
          hostSynced = true;
          applyAuthoritative(snapshot.raw, snapshot.version);
          return;
        }
      } catch {}
    }
    if (lastConfirmedRaw !== null) {
      mirrorLocal(lastConfirmedRaw);
      options.onChange(parseDesktopWidgetsSettings(lastConfirmedRaw));
      return;
    }
    const fallback = options.readLocal();
    if (fallback !== null) {
      memoryRaw = fallback;
      options.onChange(parseDesktopWidgetsSettings(fallback));
    }
  };

  const clearDebounce = () => {
    if (debounceTimer !== null) {
      clearTimer(debounceTimer);
      debounceTimer = null;
    }
  };

  const readCurrentLocalRaw = (): string | null => {
    try {
      return localQuotaFailed ? memoryRaw : options.readLocal();
    } catch {
      return memoryRaw;
    }
  };

  const drain = async (): Promise<void> => {
    if (inFlight || pendingRaw === null || !options.hasHost()) return;
    let targetLocalRaw = pendingRaw;
    pendingRaw = null;
    inFlight = true;
    const baseRaw = editBaseRaw ?? (hostSynced ? lastConfirmedRaw : null);
    const baseVersion = editBaseVersion ?? (hostSynced ? knownVersion : null);
    let attemptRaw = targetLocalRaw;
    let attemptBefore = baseRaw;
    let attemptExpectedVersion = baseVersion;
    try {
      for (let attempt = 0; attempt < MAX_CONFLICT_REBASE_ATTEMPTS; attempt += 1) {
        const response = parseSaveResult(
          await options.saveHost(attemptRaw, {
            expectedVersion: attemptExpectedVersion,
            before: attemptBefore,
            source: options.sourceId,
          }),
        );
        if (!response) {
          resetEditBaseline();
          break;
        }
        hostSynced = true;
        if (!response.conflict) {
          const committedRaw = response.raw ?? attemptRaw;
          if (response.version > knownVersion) knownVersion = response.version;
          lastConfirmedRaw = committedRaw;
          if (pendingRaw !== null) {
            const nextMerged = rebaseDesktopWidgetsSettings(targetLocalRaw, pendingRaw, committedRaw);
            const nextRaw = JSON.stringify(nextMerged);
            pendingRaw = nextRaw;
            editBaseRaw = committedRaw;
            editBaseVersion = knownVersion;
            mirrorLocal(nextRaw);
            options.onChange(nextMerged);
          } else {
            resetEditBaseline();
            if (committedRaw !== targetLocalRaw) {
              mirrorLocal(committedRaw);
              options.onChange(parseDesktopWidgetsSettings(committedRaw));
            }
          }
          break;
        }

        if (response.version > knownVersion) knownVersion = response.version;
        lastConfirmedRaw = response.raw;
        if (pendingRaw !== null) {
          targetLocalRaw = pendingRaw;
          pendingRaw = null;
        }
        if (attempt + 1 >= MAX_CONFLICT_REBASE_ATTEMPTS) {
          options.onError("conflict", new Error("desktop widgets settings conflict"));
          pendingRaw = null;
          resetEditBaseline();
          clearDebounce();
          applyAuthoritative(response.raw, response.version);
          return;
        }
        const rebased = rebaseDesktopWidgetsSettings(baseRaw, targetLocalRaw, response.raw);
        const rebasedRaw = JSON.stringify(rebased);
        const sizeError = assertUserDesktopWidgetsSize(rebased, rebasedRaw);
        if (sizeError) {
          options.onError("size", sizeError);
          pendingRaw = null;
          resetEditBaseline();
          clearDebounce();
          applyAuthoritative(response.raw, response.version);
          return;
        }
        if (rebasedRaw === response.raw) {
          resetEditBaseline();
          applyAuthoritative(response.raw, response.version);
          return;
        }
        attemptRaw = rebasedRaw;
        attemptBefore = response.raw;
        attemptExpectedVersion = response.version;
      }
    } catch (error) {
      options.onError("save-failed", error);
      pendingRaw = null;
      resetEditBaseline();
      clearDebounce();
      await revertToAuthoritative();
      return;
    } finally {
      inFlight = false;
    }
    if (skippedExternalVersion > knownVersion) {
      await reconcileSkippedExternal();
    }
    if (pendingRaw !== null && debounceTimer === null) {
      await drain();
    }
  };

  const scheduleFlush = () => {
    clearDebounce();
    if (!options.hasHost()) return;
    debounceTimer = setTimer(() => {
      debounceTimer = null;
      void drain();
    }, debounceMs);
  };

  return {
    load(): DesktopWidgetsSettings {
      const raw = readCurrentLocalRaw();
      if (raw !== null && lastConfirmedRaw === null) lastConfirmedRaw = raw;
      return parseDesktopWidgetsSettings(raw);
    },

    save(next: DesktopWidgetsSettings): DesktopWidgetsSettings {
      const normalized = normalizeDesktopWidgetsSettings(next);
      const raw = JSON.stringify(normalized);
      const sizeError = assertUserDesktopWidgetsSize(normalized, raw);
      if (sizeError) {
        options.onError("size", sizeError);
        return this.load();
      }
      if (options.hasHost() && pendingRaw === null && !inFlight && editBaseRaw === null && editBaseVersion === null) {
        editBaseRaw = hostSynced ? lastConfirmedRaw : readCurrentLocalRaw();
        editBaseVersion = hostSynced ? knownVersion : null;
      }
      mirrorLocal(raw);
      options.onChange(normalized);
      if (options.hasHost()) {
        pendingRaw = raw;
        scheduleFlush();
      } else {
        lastConfirmedRaw = raw;
      }
      return normalized;
    },

    flush(): Promise<void> {
      clearDebounce();
      return drain();
    },

    async hydrate(): Promise<void> {
      if (!options.hasHost()) return;
      try {
        const snapshot = parseIncomingPayload(await options.loadHost());
        if (!snapshot) return;
        hostSynced = true;
        if (snapshot.raw === null) {
          if (snapshot.version > knownVersion) knownVersion = snapshot.version;
          const local = options.readLocal();
          if (local !== null && local.trim() !== "" && pendingRaw === null && !inFlight) {
            const parsedLocal = parseDesktopWidgetsSettings(local);
            const normalizedLocal = JSON.stringify(parsedLocal);
            if (!assertUserDesktopWidgetsSize(parsedLocal, normalizedLocal)) {
              pendingRaw = normalizedLocal;
              lastConfirmedRaw = null;
              editBaseRaw = null;
              editBaseVersion = knownVersion;
              await drain();
            }
          }
          return;
        }
        if (pendingRaw !== null || inFlight) return;
        if (snapshot.version > 0 && snapshot.version < knownVersion) return;
        applyAuthoritative(snapshot.raw, snapshot.version);
      } catch (error) {
        options.onError("save-failed", error);
      }
    },

    onIncoming(payload: HostSettingsSnapshot | string): void {
      const incoming = parseIncomingPayload(payload);
      if (!incoming || incoming.raw === null) return;
      if (incoming.version > 0 && incoming.version <= knownVersion) return;
      if (incoming.source && incoming.source === options.sourceId) {
        hostSynced = true;
        if (incoming.version > knownVersion) knownVersion = incoming.version;
        lastConfirmedRaw = incoming.raw;
        return;
      }
      if (pendingRaw !== null || inFlight) {
        if (incoming.version > skippedExternalVersion) {
          skippedExternalVersion = incoming.version;
        }
        return;
      }
      hostSynced = true;
      applyAuthoritative(incoming.raw, incoming.version);
    },

    state() {
      return { knownVersion, hostSynced, lastConfirmedRaw, editBaseRaw, editBaseVersion, pendingRaw, inFlight };
    },
  };
}
