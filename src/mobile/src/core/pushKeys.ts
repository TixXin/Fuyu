import { derivePushKey, toBase64Url } from "./client.ts";
import { ensureDevice, ensureIdentity } from "./identity.ts";
import type { PairedDesktop } from "./pairStore.ts";
import { fuyuPush } from "./pushNative.ts";

let queue: Promise<void> = Promise.resolve();

async function write(list: readonly PairedDesktop[]) {
  const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice()]);
  const desktops = [];
  for (const { desktop } of list) {
    const key = await derivePushKey(identity.keys.privateKey, desktop.publicKey).catch(() => null);
    if (key) desktops.push({ id: desktop.id, key: toBase64Url(key) });
  }
  fuyuPush?.setPushKeys?.(JSON.stringify({ deviceId: device.id, desktops }));
}

export function syncPushKeys(list: readonly PairedDesktop[]): Promise<void> {
  if (!fuyuPush?.setPushKeys) return Promise.resolve();
  queue = queue.then(() => write(list)).catch(() => undefined);
  return queue;
}
