import type { PushSystem } from "./systemTypes.ts";

export type { LocalNotice, Permission, PushSystem } from "./systemTypes.ts";

export function installForegroundHandler(): void {}

export const nativeSystem: PushSystem | null = null;
