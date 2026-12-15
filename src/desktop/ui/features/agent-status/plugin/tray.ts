import { listAgentSessions } from "../api";
import { registerTrayAgentsProvider } from "../../plugin-kernel/trayRegistry";
import { trayAgents } from "./trayCard";

registerTrayAgentsProvider({
  read: async () => {
    const sessions = await listAgentSessions();
    return trayAgents(sessions);
  },
});
