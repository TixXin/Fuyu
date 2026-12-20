import type { AttachmentKind } from "./sessionAttachmentRules.ts";

export interface PendingUpload {
  id: string;
  deviceId: string;
  provider: string;
  sessionId: string;
  sessionDir: string;
  displayName: string;
  ext: string;
  mime: string;
  kind: AttachmentKind;
  bytes: number;
  received: number;
  next: number;
  fd: number;
  part: string;
  touched: number;
}

export interface StoredAttachment {
  id: string;
  deviceId: string;
  provider: string;
  sessionId: string;
  path: string;
  name: string;
  mime: string;
  kind: AttachmentKind;
  bytes: number;
  createdAt: number;
}

export interface AttachmentStoreOptions {
  now?: () => number;
  maxSessionBytes?: number;
  maxTotalBytes?: number;
  maxSessionFiles?: number;
  maxTotalFiles?: number;
  maxPendingPerDevice?: number;
  ttlMs?: number;
  activeGraceMs?: number;
}
