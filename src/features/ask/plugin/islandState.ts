import { createRunnerStore } from "../../plugin-kernel/runnerStore";

export type AskIsland = {
  openedAt: number;
  text: string;
  collapse: () => void;
  openTranslationSettings: () => void;
};

export const askIsland = createRunnerStore<AskIsland | null>(null);

let shown = false;

export function setAskShown(next: boolean): void {
  shown = next;
}

export function isAskShown(): boolean {
  return shown;
}
