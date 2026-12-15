import { getMediaState, sendMediaCommand } from "../api";
import { registerTrayMediaProvider } from "../../plugin-kernel/trayRegistry";
import { trayMedia } from "./trayCard";

registerTrayMediaProvider({
  read: async () => {
    const state = await getMediaState(undefined);
    return trayMedia(state);
  },
  command: async (command) => {
    const next = await sendMediaCommand(command, undefined);
    return trayMedia(next);
  },
});
