import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { normalizeAudioOutputs, type AudioOutputDevice } from "./model.ts";

export const AUDIO_OUTPUTS_CHANGED_EVENT = "audio-outputs-changed";

export async function getAudioOutputs(): Promise<AudioOutputDevice[]> {
  const raw = await invoke<unknown>("get_audio_outputs");
  return normalizeAudioOutputs(raw);
}

export async function setDefaultAudioOutput(id: string): Promise<AudioOutputDevice[]> {
  const raw = await invoke<unknown>("set_default_audio_output", { id });
  return normalizeAudioOutputs(raw);
}

export function listenAudioOutputsChanged(
  onChange: (devices: AudioOutputDevice[]) => void,
): Promise<UnlistenFn> {
  return listen<unknown>(AUDIO_OUTPUTS_CHANGED_EVENT, (event) => {
    onChange(normalizeAudioOutputs(event.payload));
  });
}
