import { prefsStore } from "../push/prefs.ts";
import { derivePushKey, toBase64Url } from "./client.ts";
import { ensureDevice, ensureIdentity } from "./identity.ts";
import type { PairedDesktop } from "./pairStore.ts";
import { fuyuPush } from "./pushNative.ts";

let queue: Promise<unknown> = Promise.resolve();
let latest: readonly PairedDesktop[] = [];

async function write(list: readonly PairedDesktop[]) {
  const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice(), prefsStore.load()]);
  const desktops = [];
  for (const { desktop } of list) {
    const key = await derivePushKey(identity.keys.privateKey, desktop.publicKey).catch(() => null);
    if (key) desktops.push({ id: desktop.id, key: toBase64Url(key) });
  }
  fuyuPush?.setPushKeys?.(JSON.stringify({ deviceId: device.id, desktops, hideBody: prefsStore.get().hideBody }));
}

function enqueue(): Promise<boolean> {
  if (!fuyuPush?.setPushKeys) return Promise.resolve(false);
  const next = queue.then(() => write(latest)).then(
    () => true,
    () => false,
  );
  queue = next;
  return next;
}

export function syncPushKeys(list: readonly PairedDesktop[]): Promise<boolean> {
  latest = list;
  return enqueue();
}

export function resyncPushKeys(): Promise<boolean> {
  return enqueue();
}
