import type { ApprovalDecisionChoice, DecideOptions } from "./sessionAllow.ts";

export const BIOMETRIC_GRACE_MS = 60_000;

export type BiometricAvailability = "unsupported" | "no-hardware" | "not-enrolled" | "ready";

export type BiometricItem = {
  key: string;
  desktopId: string;
  id: string | number;
};

export function needsBiometricCheck(decision: ApprovalDecisionChoice): boolean {
  return decision === "allow" || decision === "allowSession" || decision === "answer";
}

export function createBiometricGrace(graceMs = BIOMETRIC_GRACE_MS, now: () => number = () => Date.now()) {
  let verifiedAt: number | null = null;
  return {
    isValid(at = now()): boolean {
      return verifiedAt !== null && at >= verifiedAt && at - verifiedAt < graceMs;
    },
    markVerified(at = now()): void {
      verifiedAt = at;
    },
    invalidate(): void {
      verifiedAt = null;
    },
  };
}

export function wrapDecideWithBiometric<TItem extends BiometricItem>(options: {
  decide: (item: TItem, decision: ApprovalDecisionChoice, decideOptions?: DecideOptions) => Promise<void>;
  isEnabled: () => boolean;
  isDemo: () => boolean;
  isGraceValid: () => boolean;
  markVerified: () => void;
  authenticate: (item: TItem, decision: ApprovalDecisionChoice) => Promise<boolean>;
  isStillCurrent: (item: TItem) => boolean;
}) {
  return async (item: TItem, decision: ApprovalDecisionChoice, decideOptions?: DecideOptions): Promise<void> => {
    if (!needsBiometricCheck(decision) || options.isDemo() || !options.isEnabled() || options.isGraceValid()) {
      await options.decide(item, decision, decideOptions);
      return;
    }
    const verified = await options.authenticate(item, decision);
    if (!verified) return;
    options.markVerified();
    if (!options.isStillCurrent(item)) return;
    await options.decide(item, decision, decideOptions);
  };
}

export async function confirmSensitiveAction(options: {
  isEnabled: () => boolean;
  isDemo: () => boolean;
  isUnlocked: () => boolean;
  authenticate: () => Promise<boolean>;
  markUnlocked: () => void;
}): Promise<boolean> {
  if (options.isDemo() || !options.isEnabled() || options.isUnlocked()) return true;
  const verified = await options.authenticate();
  if (verified) options.markUnlocked();
  return verified;
}

export type ToggleBiometricOutcome =
  | { changed: false; reason: "unchanged" | "unavailable" | "cancelled" | "save-failed" }
  | { changed: true; value: boolean };

export type BiometricReadResult = { ok: true; value: unknown } | { ok: false; error: unknown };

export type BiometricSettingSnapshot = {
  enabled: boolean;
  readError: boolean;
  demoEnabled: boolean;
};

export function interpretBiometricSetting(result: BiometricReadResult): { enabled: boolean; readError: boolean } {
  if (!result.ok) return { enabled: true, readError: true };
  if (result.value === null || result.value === undefined || result.value === "off") {
    return { enabled: false, readError: false };
  }
  if (result.value === "on") return { enabled: true, readError: false };
  return { enabled: true, readError: true };
}

export function createBiometricSettingStore(deps: {
  read: () => BiometricReadResult;
  write: (value: "on" | "off") => Promise<void>;
  isDemo: () => boolean;
  onDemoChange: (listener: (active: boolean) => void) => () => void;
}) {
  const listeners = new Set<() => void>();
  let loaded = false;
  let snap: BiometricSettingSnapshot = { enabled: false, readError: false, demoEnabled: false };

  const emit = () => {
    for (const listener of listeners) listener();
  };

  const syncFromStorage = () => {
    const next = interpretBiometricSetting(deps.read());
    loaded = !next.readError;
    if (next.enabled !== snap.enabled || next.readError !== snap.readError) {
      snap = { ...snap, enabled: next.enabled, readError: next.readError };
      emit();
    }
  };

  const ensureLoaded = () => {
    if (!loaded) {
      const next = interpretBiometricSetting(deps.read());
      loaded = !next.readError;
      if (next.enabled !== snap.enabled || next.readError !== snap.readError) {
        snap = { ...snap, enabled: next.enabled, readError: next.readError };
      }
    }
    return snap;
  };

  deps.onDemoChange(() => {
    if (snap.demoEnabled) {
      snap = { ...snap, demoEnabled: false };
      emit();
    }
  });

  return {
    getSnapshot(): BiometricSettingSnapshot {
      return ensureLoaded();
    },
    isEnabled(): boolean {
      return ensureLoaded().enabled;
    },
    hasReadError(): boolean {
      return ensureLoaded().readError;
    },
    isDemoEnabled(): boolean {
      return snap.demoEnabled;
    },
    refresh(): void {
      syncFromStorage();
    },
    setDemoEnabled(on: boolean): void {
      if (!deps.isDemo() || snap.demoEnabled === on) return;
      snap = { ...snap, demoEnabled: on };
      emit();
    },
    async setEnabled(on: boolean): Promise<void> {
      if (deps.isDemo()) return;
      await deps.write(on ? "on" : "off");
      loaded = true;
      if (snap.enabled !== on || snap.readError) {
        snap = { ...snap, enabled: on, readError: false };
        emit();
      }
    },
    subscribe(listener: () => void): () => void {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

export async function toggleBiometricSetting(options: {
  current: boolean;
  next: boolean;
  demo: boolean;
  availability: BiometricAvailability;
  authenticate: (intent: "enable" | "disable") => Promise<boolean>;
  save: (next: boolean) => Promise<void>;
  markVerified: () => void;
  invalidate: () => void;
}): Promise<ToggleBiometricOutcome> {
  if (options.next === options.current) return { changed: false, reason: "unchanged" };
  if (options.demo) {
    return { changed: true, value: options.next };
  }
  if (options.next && options.availability !== "ready") {
    return { changed: false, reason: "unavailable" };
  }
  const ok = await options.authenticate(options.next ? "enable" : "disable");
  if (!ok) return { changed: false, reason: "cancelled" };
  try {
    await options.save(options.next);
  } catch {
    return { changed: false, reason: "save-failed" };
  }
  if (options.next) options.markVerified();
  else options.invalidate();
  return { changed: true, value: options.next };
}
