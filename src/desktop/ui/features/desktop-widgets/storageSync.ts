import { utf8ByteLength } from "./appearance.ts";
import {
  DESKTOP_WIDGETS_SAVE_DEBOUNCE_MS,
  MAX_DESKTOP_WIDGETS_LAYOUT_BYTES,
} from "./constants.ts";
import { normalizeDesktopWidgetsSettings, parseDesktopWidgetsSettings } from "./model.ts";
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
  let memoryRaw: string | null = null;
  let localQuotaFailed = false;
  let pendingRaw: string | null = null;
  let inFlight = false;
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

  const applyAuthoritative = (raw: string | null, version: number): void => {
    if (version > knownVersion) knownVersion = version;
    lastConfirmedRaw = raw;
    if (raw === null) return;
    mirrorLocal(raw);
    options.onChange(parseDesktopWidgetsSettings(raw));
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

  const drain = async (): Promise<void> => {
    if (inFlight || pendingRaw === null || !options.hasHost()) return;
    const rawToSave = pendingRaw;
    pendingRaw = null;
    inFlight = true;
    const expectedVersion = hostSynced ? knownVersion : null;
    const before = hostSynced ? lastConfirmedRaw : null;
    try {
      const response = parseSaveResult(
        await options.saveHost(rawToSave, {
          expectedVersion,
          before,
          source: options.sourceId,
        }),
      );
      if (response) {
        hostSynced = true;
        if (response.conflict) {
          options.onError("conflict", new Error("desktop widgets settings conflict"));
          pendingRaw = null;
          clearDebounce();
          applyAuthoritative(response.raw, response.version);
          return;
        }
        if (response.version > knownVersion) knownVersion = response.version;
        lastConfirmedRaw = response.raw ?? rawToSave;
      }
    } catch (error) {
      options.onError("save-failed", error);
      pendingRaw = null;
      clearDebounce();
      await revertToAuthoritative();
      return;
    } finally {
      inFlight = false;
    }
    if (pendingRaw !== null && debounceTimer === null) {
      void drain();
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
      try {
        const local = options.readLocal();
        const raw = localQuotaFailed ? memoryRaw : local;
        if (raw !== null && lastConfirmedRaw === null) lastConfirmedRaw = raw;
        return parseDesktopWidgetsSettings(raw);
      } catch {
        return parseDesktopWidgetsSettings(memoryRaw);
      }
    },

    save(next: DesktopWidgetsSettings): DesktopWidgetsSettings {
      const normalized = normalizeDesktopWidgetsSettings(next);
      const raw = JSON.stringify(normalized);
      const bytes = utf8ByteLength(raw);
      if (bytes > MAX_DESKTOP_WIDGETS_LAYOUT_BYTES) {
        options.onError(
          "size",
          new Error(`desktop widgets layout (${bytes} bytes) exceeds ${MAX_DESKTOP_WIDGETS_LAYOUT_BYTES}-byte limit`),
        );
        return this.load();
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
          if (local !== null && local.trim() !== "" && pendingRaw === null) {
            const normalizedLocal = JSON.stringify(parseDesktopWidgetsSettings(local));
            if (utf8ByteLength(normalizedLocal) <= MAX_DESKTOP_WIDGETS_LAYOUT_BYTES) {
              pendingRaw = normalizedLocal;
              lastConfirmedRaw = null;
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
        if (incoming.version > knownVersion) knownVersion = incoming.version;
        lastConfirmedRaw = incoming.raw;
        return;
      }
      hostSynced = true;
      applyAuthoritative(incoming.raw, incoming.version);
    },

    state() {
      return { knownVersion, hostSynced, lastConfirmedRaw, pendingRaw, inFlight };
    },
  };
}
