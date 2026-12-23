import { createRunnerStore } from "../../plugin-kernel/runnerStore";

export type TextActionsIsland = {
  openedAt: number;
  text: string;
  isUnsaved: boolean;
  openTranslationSettings: () => void;
};

export const textActionsIsland = createRunnerStore<TextActionsIsland | null>(null);
