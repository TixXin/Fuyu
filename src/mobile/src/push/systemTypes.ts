import type { PresentedNotice } from "./cleanup.ts";

export type Permission = "granted" | "denied" | "undetermined";
export type LocalNotice = { title: string; body: string; data: Record<string, string> };

export type PushSystem = {
  platform: "apns" | "fcm";
  environment: "production" | "sandbox";
  language(): "zh" | "en";
  permission(): Promise<Permission>;
  request(): Promise<Permission>;
  token(): Promise<string | null>;
  onToken(listener: (token: string) => void): () => void;
  presented(): Promise<PresentedNotice[]>;
  dismiss(ids: string[]): Promise<void>;
  dismissAll(): Promise<void>;
  setBadge(count: number): Promise<void>;
  showLocal(notice: LocalNotice): Promise<void>;
  openSettings(): Promise<void>;
};
