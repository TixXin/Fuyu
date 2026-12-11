import { AppWindow, SquareTerminal, type LucideIcon } from "lucide-react";
import type { SessionHost } from "../api";

type HandBackText = {
  terminal: string;
  terminalHint: string;
  backTo: (app: string) => string;
  backToHint: (app: string) => string;
};

export function handBackLabel(host: SessionHost | null | undefined, text: HandBackText): { label: string; hint: string; icon: LucideIcon } {
  if (!host || host.kind === "terminal" || host.kind === "remote" || !host.name) {
    return { label: text.terminal, hint: text.terminalHint, icon: SquareTerminal };
  }
  return { label: text.backTo(host.name), hint: text.backToHint(host.name), icon: AppWindow };
}
