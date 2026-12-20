export function mobileNewSessionMock(command: string, args: Record<string, unknown>): unknown {
  switch (command) {
    case "get_mobile_new_session_grant":
      return {
        grant: { enabled: false, allowedDevices: [], dirs: [], agents: [], maxPermissionMode: "default", updatedAt: 0 },
        logs: [],
        pairedDevices: [],
        recentDirs: [],
        installedAgents: [{ provider: "claudeCode", installed: true }],
        runningCount: 0,
      };
    case "set_mobile_new_session_grant":
      return { ...(args.input as Record<string, unknown>), dirs: [], updatedAt: Date.now() };
    case "clear_mobile_new_session_log":
      return null;
    case "stop_mobile_new_sessions":
      return 0;
    default:
      return undefined;
  }
}
