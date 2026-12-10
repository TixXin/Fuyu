import type { VideoModule } from "../types";
import { copyFor } from "./copy";
import { beats, script } from "./script";
import { seed } from "./seed";
import { windows } from "./windows";

const video: VideoModule = {
  id: "002-agents",
  durationMs: (lang) => beats(lang).total,
  bgm: "002-agents.mp3",
  windows,
  endCard: (lang) => copyFor(lang).end,
  seed,
  script,
};

export default video;
