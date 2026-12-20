import type { SystemPermission } from "../../../src/desktop/ui/lib/system-permissions/api";

export const mockSystemPermissions = {
  list: [] as SystemPermission[],
  requests: [] as string[],
  opens: [] as string[],
};

export function systemPermissionsMock(command: string, args: Record<string, unknown>) {
  switch (command) {
    case "get_system_permissions":
      return mockSystemPermissions.list.map((item) => ({ ...item }));
    case "request_system_permission":
      mockSystemPermissions.requests.push(String(args.kind ?? ""));
      return false;
    case "open_system_permission":
      mockSystemPermissions.opens.push(String(args.kind ?? ""));
      return null;
    default:
      return undefined;
  }
}
