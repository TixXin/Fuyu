import { requireOptionalNativeModule } from "expo";

export type LiveSupportInfo = {
  supported: boolean;
  enabled: boolean;
  frequentPushes: boolean;
  promoted?: boolean;
};

export type LiveNativePayload = {
  desktopId: string;
  ts?: number;
  seq?: number;
  boot?: string;
  state: "working" | "waiting" | "question" | "yourTurn" | "done" | "error";
  agent: string;
  category: "reading" | "editing" | "running" | "searching" | "thinking" | "working";
  count: number;
  startedAt: number;
  computer: string;
  title?: string;
  screen?: string;
  provider?: string;
  sessionId?: string;
  approvalId?: string;
  usePushToken?: boolean;
  dismissAfterSeconds?: number;
};

export type LiveTokenEvent = {
  desktopId: string;
  activityId: string;
  token: string;
  frequentPushes?: boolean;
};

export type WakePacketTarget = {
  mac: string;
  broadcast: string;
  port: number;
};

export type FuyuPushModule = {
  keychainSharedGroup?: string;
  keychainOwnGroup?: string;
  setPushKeys?(json: string): void;
  clearPushKeys?(): void;
  setScreenSecure?(on: boolean): Promise<void>;
  displayName?(uri: string): string | null;
  openPush?(envelope: string): string | null;
  startKeepAlive?(): void;
  stopKeepAlive?(): void;
  keepAliveRunning?(): boolean;
  liveSupported?(): LiveSupportInfo;
  startLiveActivity?(payload: LiveNativePayload): Promise<{ ok: boolean; activityId?: string; frequentPushes?: boolean; code?: string; message?: string }>;
  updateLiveActivity?(payload: LiveNativePayload): Promise<boolean>;
  endLiveActivity?(payload: Partial<LiveNativePayload> & { desktopId: string }): Promise<boolean>;
  holdBackgroundTime?(): void;
  releaseBackgroundTime?(): void;
  sendWakePacket?(targets: WakePacketTarget[]): Promise<{ sent: number; failed: number }>;
  excludeFromBackup?(uri: string): Promise<boolean>;
  addListener?(eventName: "onLiveToken", listener: (event: LiveTokenEvent) => void): { remove(): void };
};

export const fuyuPush = requireOptionalNativeModule<FuyuPushModule>("FuyuPush");
