import { BUILTINS, findSurface, type SurfaceInfo } from "../../core/surfaces.ts";

export type DesktopAbout = {
  methods?: string[];
  protocol?: number;
  controlAllowed?: boolean;
  keepAwake?: boolean;
  keepAwakeActive?: boolean;
};

export type ComputerViewState =
  | {
      kind: "ready";
      refreshError: null | "error" | "timeout";
      partialOld: boolean;
      allBlocked: boolean;
      empty: boolean;
    }
  | { kind: "outdated" }
  | { kind: "error"; timedOut: boolean }
  | { kind: "offline" }
  | { kind: "connecting" }
  | { kind: "loading" };

const UNSUPPORTED_CODES = new Set(["UNKNOWN_METHOD", "METHOD_NOT_FOUND", "NOT_DECLARED"]);

export function readDesktopAbout(value: unknown): DesktopAbout | null {
  if (!value || typeof value !== "object") return null;
  const record = value as Record<string, unknown>;
  const methods = Array.isArray(record.methods) ? record.methods.filter((item): item is string => typeof item === "string") : undefined;
  const protocol = typeof record.protocol === "number" ? record.protocol : undefined;
  const controlAllowed = typeof record.controlAllowed === "boolean" ? record.controlAllowed : undefined;
  const keepAwake = typeof record.keepAwake === "boolean" ? record.keepAwake : undefined;
  const keepAwakeActive = typeof record.keepAwakeActive === "boolean" ? record.keepAwakeActive : undefined;
  return {
    ...(methods ? { methods } : {}),
    ...(protocol !== undefined ? { protocol } : {}),
    ...(controlAllowed !== undefined ? { controlAllowed } : {}),
    ...(keepAwake !== undefined ? { keepAwake } : {}),
    ...(keepAwakeActive !== undefined ? { keepAwakeActive } : {}),
  };
}

export function isSurfacesUnsupported(about: DesktopAbout | null, error: string | null): boolean {
  if (error && UNSUPPORTED_CODES.has(error)) return true;
  if (about && Array.isArray(about.methods) && !about.methods.includes("surfaces.list")) return true;
  return false;
}

export function resolveComputerViewState(input: {
  online: boolean;
  connecting: boolean;
  surfaces: SurfaceInfo[] | null;
  error: string | null;
  timedOut: boolean;
  about: DesktopAbout | null;
}): ComputerViewState {
  const { online, connecting, surfaces, error, timedOut, about } = input;
  if (online && isSurfacesUnsupported(about, error)) return { kind: "outdated" };
  if (surfaces !== null) {
    const refreshError = online ? (error ? "error" : timedOut ? "timeout" : null) : null;
    const partialOld = surfaces.length > 0 && !findSurface(surfaces, BUILTINS.media);
    const allBlocked = surfaces.length > 0 && surfaces.every((item) => !item.allowed.read);
    return { kind: "ready", refreshError, partialOld, allBlocked, empty: surfaces.length === 0 };
  }
  if (!online) return { kind: connecting ? "connecting" : "offline" };
  if (error) return { kind: "error", timedOut: false };
  if (timedOut) return { kind: "error", timedOut: true };
  return { kind: "loading" };
}
