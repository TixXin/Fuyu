import { useEffect, useRef } from "react";
import { soundV1, type SoundEvent, type SoundPlayRequestEvent } from "@fuyu/plugin-services";
import ack from "../../../assets/sounds/thumb-piano/ack.wav";
import approval from "../../../assets/sounds/thumb-piano/approval.wav";
import compact from "../../../assets/sounds/thumb-piano/compact.wav";
import complete from "../../../assets/sounds/thumb-piano/complete.wav";
import error from "../../../assets/sounds/thumb-piano/error.wav";
import idle from "../../../assets/sounds/thumb-piano/idle.wav";
import question from "../../../assets/sounds/thumb-piano/question.wav";
import quotaLow from "../../../assets/sounds/thumb-piano/quotaLow.wav";
import quotaReset from "../../../assets/sounds/thumb-piano/quotaReset.wav";
import start from "../../../assets/sounds/thumb-piano/start.wav";
import { playSound } from "../../../lib/sound/playSound";
import { listInstalledSoundPacks, readInstalledSoundPackFile, type RawSoundPack } from "../../../lib/sound/api";
import { windowServices } from "../services";

const BUILTIN_URLS: Record<SoundEvent, string> = {
  start,
  complete,
  error,
  approval,
  question,
  ack,
  compact,
  idle,
  quotaLow,
  quotaReset,
  notify: ack,
  warning: approval,
};

type SoundRunnerProps = {
  quiet?: boolean;
};

export function SoundBusRunner({ quiet = false }: SoundRunnerProps) {
  const packsRef = useRef<RawSoundPack[]>([]);
  const blobUrlsRef = useRef<Map<string, string>>(new Map());

  useEffect(() => {
    const sound = windowServices.get(soundV1);
    const pushPolicy = () => {
      void sound.setPolicy({ muted: false, quietHours: Boolean(quiet) }).catch(() => undefined);
    };
    pushPolicy();
    return windowServices.watch(pushPolicy);
  }, [quiet]);

  useEffect(() => {
    const sound = windowServices.get(soundV1);
    const blobUrls = blobUrlsRef.current;
    let cancelled = false;
    const syncLocalPacks = async () => {
      try {
        const listed = await listInstalledSoundPacks();
        if (cancelled) return;
        packsRef.current = listed;
        const summaries = listed
          .filter((pack) => !pack.fromPlugin)
          .map((pack) => ({
            id: pack.id,
            name: pack.nameEn ? { "zh-CN": pack.name, en: pack.nameEn } : pack.name,
            plugin: null,
            builtin: false,
            events: Object.keys(pack.sounds) as SoundEvent[],
          }));
        await sound.reportPacks({ packs: summaries }).catch(() => undefined);
      } catch {
        packsRef.current = [];
      }
    };
    void syncLocalPacks();
    const offWatch = windowServices.watch(() => void syncLocalPacks());
    const offPlay = sound.on("playRequested", (request: SoundPlayRequestEvent) => {
      void (async () => {
        const volume = request.volume ?? 0.7;
        let url: string | null = null;
        if (request.pack && request.pack !== "thumb-piano") {
          let pack = packsRef.current.find((item) => item.id === request.pack);
          if (!pack) {
            await syncLocalPacks();
            pack = packsRef.current.find((item) => item.id === request.pack);
          }
          const file = pack?.sounds[request.event];
          if (pack && file) {
            const key = `${pack.id}/${file}`;
            url = blobUrls.get(key) ?? null;
            if (!url) {
              try {
                const bytes = await readInstalledSoundPackFile(pack.id, file);
                url = URL.createObjectURL(new Blob([bytes]));
                blobUrls.set(key, url);
              } catch {
                url = null;
              }
            }
          }
        }
        await playSound(url ?? BUILTIN_URLS[request.event], volume).catch(() => undefined);
      })();
    });
    return () => {
      cancelled = true;
      offWatch();
      offPlay();
      for (const url of blobUrls.values()) URL.revokeObjectURL(url);
      blobUrls.clear();
    };
  }, []);

  return null;
}
