export interface HostConnection {
  enabled: boolean;
  port: number | null;
  token: string | null;
  generation: number | null;
  safeMode?: HostSafeMode | null;
  node?: HostNodeStatus | null;
}

export type HostNodeTried = { path: string } & (
  | { reason: "shared" }
  | { reason: "relative" }
  | { reason: "old"; version: string; minimum: string }
  | { reason: "broken"; detail: string }
);

export type HostNodeStatus =
  | { state: "checking" }
  | { state: "downloading"; downloaded: number; total: number | null; source?: string | null }
  | { state: "failed"; error: string; cause?: "network" | "disk" | "other"; tried?: HostNodeTried[] }
  | { state: "ready" };

export interface HostSafeMode {
  mode: "third-party" | "foundation" | "minimal";
  cause: "variable" | "shift" | "failures";
  failures: number;
}

export type HostMemoryMeasure = "private-working-set" | "phys-footprint";

export interface HostMemory {
  pid: number;
  bytes: number;
  measure: HostMemoryMeasure;
}

export interface HostNodeArchiveGuide {
  version: string;
  fileName: string;
  extension: "zip" | "tar.xz";
  sha256: string;
  urls: string[];
}

export type BuiltinPluginKind = "essential" | "builtin";

export interface BackgroundStatus {
  name: string;
  registered: boolean;
  running: boolean;
}

export interface BuiltinPlugin {
  id: string;
  kind: BuiltinPluginKind;
  enabled: boolean;
  supersededBy?: string;
  retired?: boolean;
  background: BackgroundStatus[];
  config: Readonly<Record<string, unknown>>;
}

export type BuiltinConfigValue = boolean | number | string;

export interface BuiltinWindowUsage {
  id: string;
  items: number;
  listening: number;
  calls: number;
  services: number;
}

export interface BuiltinDiagnosticsReport {
  id: number;
  window: string;
  plugins: BuiltinWindowUsage[];
}

export interface PendingPluginPackage {
  fileName: string;
  base64: string;
}

export type SystemControlScope =
  | "audio"
  | "display"
  | "power"
  | "apps"
  | "computer"
  | "windows-read"
  | "windows-write"
  | "radio"
  | "input"
  | "capture-screen"
  | "drag-files"
  | "biometrics"
  | "agents-transcript"
  | "clipboard-read";

export type PluginSystemGrant = {
  pluginId: string;
  scopes: SystemControlScope[];
  updatedAt: number;
};

export type SystemControlAuditOutcome =
  | "succeeded"
  | "denied"
  | "rateLimited"
  | "failed"
  | "screenLocked"
  | "restrictedApp"
  | "stopped"
  | "stale";

export type SystemControlAuditEntry = {
  at: number;
  pluginId: string;
  scope: SystemControlScope;
  action: string;
  outcome: SystemControlAuditOutcome;
  target?: string;
};

export type PointerScope = "region" | "global";

export type PluginPointerGrant = {
  pluginId: string;
  scopes: PointerScope[];
  updatedAt: number;
};

export type PointerAuditOutcome = "succeeded" | "denied" | "revoked";

export type PointerAuditEntry = {
  at: number;
  pluginId: string;
  scope: PointerScope;
  action: string;
  outcome: PointerAuditOutcome;
};

export type ActivePointerWatcher = {
  pluginId: string;
  regionCount: number;
  global: boolean;
};
