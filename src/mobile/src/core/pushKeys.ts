import { prefsStore } from "../push/prefs.ts";
import { derivePushKey, toBase64Url } from "./client.ts";
import { ensureDevice, ensureIdentity } from "./identity.ts";
import type { PairedDesktop } from "./pairStore.ts";
import { fuyuPush } from "./pushNative.ts";

type Desktops = readonly Pick<PairedDesktop, "desktop">[];
export type Saved = { ok: boolean; hidden: boolean | null };

let queue: Promise<unknown> = Promise.resolve();
let latest: Desktops | null = null;
let hidden: boolean | null = null;

async function save(list: Desktops, orClear: boolean): Promise<boolean> {
  const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice(), prefsStore.load()]);
  const desktops = [];
  for (const { desktop } of list) {
    const key = await derivePushKey(identity.keys.privateKey, desktop.publicKey).catch(() => null);
    if (key) desktops.push({ id: desktop.id, key: toBase64Url(key) });
  }
  const hideBody = prefsStore.get().hideBody;
  try {
    fuyuPush?.setPushKeys?.(JSON.stringify({ deviceId: device.id, desktops, hideBody }));
  } catch (error) {
    if (!orClear || !hideBody || hidden === true || !fuyuPush?.clearPushKeys) throw error;
    fuyuPush.clearPushKeys();
  }
  return hideBody;
}

function enqueue(reread?: () => Promise<Desktops>): Promise<Saved> {
  if (!fuyuPush?.setPushKeys) return Promise.resolve({ ok: false, hidden });
  const next = queue.then(async (): Promise<Saved> => {
    try {
      if (!latest && reread) {
        const read = await reread();
        latest ??= read;
      }
      if (!latest) return { ok: false, hidden };
      hidden = await save(latest, Boolean(reread));
      return { ok: true, hidden };
    } catch {
      return { ok: false, hidden };
    }
  });
  queue = next;
  return next;
}

export function syncPushKeys(list: Desktops): Promise<boolean> {
  latest = list;
  return enqueue().then(({ ok }) => ok);
}

export function resyncPushKeys(reread: () => Promise<Desktops>): Promise<Saved> {
  return enqueue(reread);
}
