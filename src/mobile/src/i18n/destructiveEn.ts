import type { destructiveZh } from "./destructiveZh.ts";

export const destructiveEn: Record<keyof typeof destructiveZh, string> = {
  pcDestructiveTitle: "Run \"{name}\"?",
  pcDestructiveBody: "This may not be undoable. Run it now?",
  pcDestructiveOk: "Run",
  pcDestructiveDone: "Ran \"{name}\"",
};
