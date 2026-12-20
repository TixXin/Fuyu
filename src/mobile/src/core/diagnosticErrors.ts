import { isDemoMode } from "./demoGuard.ts";
import { sanitizeDiagnosticText, type DiagnosticErrorEntry } from "./diagnosticsReport.ts";

const MAX_ENTRIES = 10;
const EMPTY: readonly DiagnosticErrorEntry[] = [];

export class DiagnosticErrorLog {
  private entries: DiagnosticErrorEntry[] = [];
  private listeners = new Set<() => void>();

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  snapshot = (): readonly DiagnosticErrorEntry[] => (isDemoMode() ? EMPTY : this.entries);

  record(code: string, at = Date.now()) {
    if (isDemoMode()) return;
    const cleaned = sanitizeDiagnosticText(code).trim();
    if (!cleaned) return;
    this.entries = [...this.entries, { code: cleaned, at }].slice(-MAX_ENTRIES);
    this.notify();
  }

  clear() {
    if (isDemoMode()) return;
    if (this.entries.length === 0) return;
    this.entries = [];
    this.notify();
  }

  private notify() {
    for (const listener of this.listeners) listener();
  }
}

export const diagnosticErrors = new DiagnosticErrorLog();
