import { invoke } from "@tauri-apps/api/core";

export interface RawSoundPack {
  id: string;
  name: string;
  nameEn?: string;
  author: string;
  license: string;
  sounds: Record<string, string>;
  fromPlugin?: boolean;
}

export function listInstalledSoundPacks(): Promise<RawSoundPack[]> {
  return invoke<RawSoundPack[]>("list_sound_packs");
}

export function readInstalledSoundPackFile(id: string, file: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("read_sound_pack_file", { id, file });
}
