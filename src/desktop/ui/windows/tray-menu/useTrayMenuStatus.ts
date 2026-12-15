import { useCallback, useState } from "react";
import {
  getTrayAgentsProvider,
  getTrayMediaProvider,
  getTrayMeetingProvider,
  type TrayAgents,
  type TrayMedia,
  type TrayMediaCommand,
  type TrayMeeting,
} from "../../features/plugin-kernel/trayRegistry";

type StatusData = { media: TrayMedia | null; meeting: TrayMeeting | null; agents: TrayAgents | null; now: number };

const EMPTY: StatusData = { media: null, meeting: null, agents: null, now: 0 };

function settle<T>(promise: Promise<T>, label: string): Promise<T | null> {
  return promise.catch((error: unknown) => {
    console.error(`Failed to read ${label} for the tray card`, error);
    return null;
  });
}

export function useTrayMenuStatus() {
  const [status, setStatus] = useState<StatusData>(EMPTY);

  const refresh = useCallback(async () => {
    const now = Date.now();
    const mediaProvider = getTrayMediaProvider();
    const meetingProvider = getTrayMeetingProvider();
    const agentsProvider = getTrayAgentsProvider();
    const [media, meeting, agents] = await Promise.all([
      mediaProvider ? settle(mediaProvider.read(), "media") : Promise.resolve(null),
      meetingProvider ? settle(meetingProvider.read(now), "calendar") : Promise.resolve(null),
      agentsProvider ? settle(agentsProvider.read(), "agent sessions") : Promise.resolve(null),
    ]);
    setStatus({ media, meeting, agents, now });
  }, []);

  const media = useCallback(async (command: TrayMediaCommand) => {
    const provider = getTrayMediaProvider();
    if (!provider) return;
    const done = await settle(provider.command(command).then((next) => ({ next })), "media");
    if (done) setStatus((current) => ({ ...current, media: done.next }));
  }, []);

  const join = useCallback(async () => {
    const link = status.meeting?.link;
    const provider = getTrayMeetingProvider();
    if (link && provider) await settle(provider.join(link), "the meeting link");
  }, [status.meeting]);

  return { status, refresh, media, join };
}
