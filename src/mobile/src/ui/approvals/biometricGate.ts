import type { ApprovalDecisionChoice, DecideOptions } from "./sessionAllow.ts";

export const BIOMETRIC_GRACE_MS = 60_000;

export type BiometricAvailability = "unsupported" | "no-hardware" | "not-enrolled" | "ready";

export type BiometricItem = {
  key: string;
  desktopId: string;
  id: string | number;
};

export function needsBiometricCheck(decision: ApprovalDecisionChoice): boolean {
  return decision === "allow" || decision === "allowSession";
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

export type ToggleBiometricOutcome =
  | { changed: false; reason: "unchanged" | "unavailable" | "cancelled" }
  | { changed: true; value: boolean };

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
  if (options.next && !options.demo && options.availability !== "ready") {
    return { changed: false, reason: "unavailable" };
  }
  if (!options.demo) {
    const ok = await options.authenticate(options.next ? "enable" : "disable");
    if (!ok) return { changed: false, reason: "cancelled" };
  }
  await options.save(options.next);
  if (options.next) options.markVerified();
  else options.invalidate();
  return { changed: true, value: options.next };
}
