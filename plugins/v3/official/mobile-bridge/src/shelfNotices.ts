import type { Context } from "@fuyu/plugin-base";
import { currentLocale } from "./locale.ts";
import type { ShelfNotices } from "./shelfTransfer.ts";

const COPY = {
  "zh-CN": {
    receiving: (device: string, name: string) => `${device} 正在传 ${name}`,
    received: (device: string) => `${device} 放到了文件架`,
  },
  en: {
    receiving: (device: string, name: string) => `${device} is sending ${name}`,
    received: (device: string) => `${device} put it on the file shelf`,
  },
};

const activityId = (upload: string) => `shelf-${upload.replace(/[^A-Za-z0-9_-]/g, "").slice(0, 40)}`;
const clip = (value: string, max: number) => (value.length > max ? `${value.slice(0, max - 1)}…` : value);

function quietly(run: () => unknown) {
  try {
    void Promise.resolve(run()).catch(() => undefined);
  } catch {
    return;
  }
}

export function islandNotices(ctx: Context): ShelfNotices {
  const copy = () => COPY[currentLocale()];
  return {
    receiving: (id, device, name, progress) => quietly(() => ctx.activities.start(activityId(id), { title: clip(copy().receiving(device, name), 120), progress, icon: "download" })),
    received: (id, device, name) => quietly(() => ctx.activities.end(activityId(id), { title: clip(name, 120), body: copy().received(device) })),
    dropped: (id) => quietly(() => ctx.activities.remove(activityId(id))),
  };
}
