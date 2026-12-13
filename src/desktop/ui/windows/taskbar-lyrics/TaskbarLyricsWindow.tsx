import type { MediaCommand } from "../../features/media/api";
import { TaskbarLyrics } from "../../features/media/taskbar/TaskbarLyrics";
import { openMusicOnIsland, type TaskbarLyricsRequest } from "../../features/media/taskbar/api";
import { taskbarLyricsWidth } from "../../features/media/taskbar/taskbarLyricsActive";
import { useTaskbarLyricsFeed } from "../../features/media/taskbar/useTaskbarLyricsFeed";
import { useTaskbarLyricsDock } from "./useTaskbarLyricsDock";

const COMMANDS: Record<Exclude<TaskbarLyricsRequest, "open">, MediaCommand> = {
  previous: "media_previous",
  "play-pause": "media_play_pause",
  next: "media_next",
};

export function TaskbarLyricsWindow() {
  const { feed, runMediaCommand } = useTaskbarLyricsFeed();
  const dock = useTaskbarLyricsDock(taskbarLyricsWidth(feed));
  const request = (next: TaskbarLyricsRequest) => {
    if (next === "open") void openMusicOnIsland().catch(() => undefined);
    else void runMediaCommand(COMMANDS[next]);
  };
  return <TaskbarLyrics feed={feed} light={dock?.light === true} onRequest={request} />;
}
