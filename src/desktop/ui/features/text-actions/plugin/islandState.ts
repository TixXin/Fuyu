import { createRunnerStore } from "../../plugin-kernel/runnerStore";

export type TextActionsIsland = {
  openedAt: number;
  text: string;
  openTranslationSettings: () => void;
};

export const textActionsIsland = createRunnerStore<TextActionsIsland | null>(null);
