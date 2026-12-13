import { requireOptionalNativeModule } from "expo";

export type FuyuPushModule = {
  keychainSharedGroup?: string;
  keychainOwnGroup?: string;
  setPushKeys?(json: string): void;
  clearPushKeys?(): void;
  openPush?(envelope: string): string | null;
  startKeepAlive?(): void;
  stopKeepAlive?(): void;
  keepAliveRunning?(): boolean;
};

export const fuyuPush = requireOptionalNativeModule<FuyuPushModule>("FuyuPush");
