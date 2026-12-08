import type { MediaCommand } from "../api";
import type { TaskbarLyricsFeed, TaskbarLyricsRequest } from "./api";

export type TaskbarLyricsRequestHandlers = {
  feed: TaskbarLyricsFeed;
  runMediaCommand: (command: MediaCommand) => Promise<void> | void;
  openMusic: () => void;
  focusIsland?: () => Promise<boolean>;
  sendFeed: (feed: TaskbarLyricsFeed) => Promise<void> | void;
  onFocusError?: (error: unknown) => void;
};

const COMMANDS: Partial<Record<TaskbarLyricsRequest, MediaCommand>> = {
  previous: "media_previous",
  "play-pause": "media_play_pause",
  next: "media_next",
};

export function handleTaskbarLyricsRequest(
  request: TaskbarLyricsRequest,
  handlers: TaskbarLyricsRequestHandlers,
): void {
  const command = COMMANDS[request];
  if (command) {
    void handlers.runMediaCommand(command);
    return;
  }
  if (request === "open") {
    handlers.openMusic();
    if (handlers.focusIsland) {
      void handlers.focusIsland().catch((error) => {
        if (handlers.onFocusError) handlers.onFocusError(error);
        else console.error("Failed to focus the island for the taskbar lyrics", error);
      });
    }
    return;
  }
  void handlers.sendFeed(handlers.feed);
}
