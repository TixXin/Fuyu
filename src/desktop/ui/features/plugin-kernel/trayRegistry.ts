export type TrayMedia = {
  title: string | null;
  artist: string | null;
  source: string | null;
  thumbnail: string | null;
  playing: boolean;
  progress: number;
  canNext: boolean;
  canPlayPause?: boolean;
};

export type TrayMeeting = {
  title: string;
  startMs: number;
  endMs: number;
  link: string | null;
};

export type TrayAgents = {
  running: number;
  waiting: number;
};

export type TrayMediaCommand = "media_play_pause" | "media_next";

export type TrayMediaProvider = {
  read: () => Promise<TrayMedia | null>;
  command: (command: TrayMediaCommand) => Promise<TrayMedia | null>;
};

export type TrayMeetingProvider = {
  read: (now: number) => Promise<TrayMeeting | null>;
  join: (link: string) => Promise<void>;
};

export type TrayAgentsProvider = {
  read: () => Promise<TrayAgents | null>;
};

export type TrayShortcutKey = "screenshot" | "clipboard";

export type TrayShortcutProvider = {
  readSync?: () => string | null;
  readAsync?: () => Promise<string | null>;
  cacheMs?: number;
};

export const MEETING_LOOKAHEAD_MS = 12 * 60 * 60 * 1000;

let mediaProvider: TrayMediaProvider | null = null;
let meetingProvider: TrayMeetingProvider | null = null;
let agentsProvider: TrayAgentsProvider | null = null;
let screenshotDelays: readonly number[] = [];
const shortcutProviders = new Map<TrayShortcutKey, TrayShortcutProvider>();

export function registerTrayMediaProvider(provider: TrayMediaProvider) {
  mediaProvider = provider;
  return () => {
    if (mediaProvider === provider) mediaProvider = null;
  };
}

export function getTrayMediaProvider(): TrayMediaProvider | null {
  return mediaProvider;
}

export function registerTrayMeetingProvider(provider: TrayMeetingProvider) {
  meetingProvider = provider;
  return () => {
    if (meetingProvider === provider) meetingProvider = null;
  };
}

export function getTrayMeetingProvider(): TrayMeetingProvider | null {
  return meetingProvider;
}

export function registerTrayAgentsProvider(provider: TrayAgentsProvider) {
  agentsProvider = provider;
  return () => {
    if (agentsProvider === provider) agentsProvider = null;
  };
}

export function getTrayAgentsProvider(): TrayAgentsProvider | null {
  return agentsProvider;
}

export function registerTrayShortcutProvider(key: TrayShortcutKey, provider: TrayShortcutProvider) {
  shortcutProviders.set(key, provider);
  return () => {
    if (shortcutProviders.get(key) === provider) shortcutProviders.delete(key);
  };
}

export function getTrayShortcutProvider(key: TrayShortcutKey): TrayShortcutProvider | null {
  return shortcutProviders.get(key) ?? null;
}

export function registerTrayScreenshotDelays(delays: readonly number[]) {
  screenshotDelays = delays;
  return () => {
    if (screenshotDelays === delays) screenshotDelays = [];
  };
}

export function getTrayScreenshotDelays(): readonly number[] {
  return screenshotDelays;
}
