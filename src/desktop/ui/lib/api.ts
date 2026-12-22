import { invoke, isTauri } from "@tauri-apps/api/core";

export type PlatformFeature = "clipboard" | "screenshot" | "translation" | "music" | "qq" | "wechat" | "agentConnect" | "agentRemote";

export type PlatformSupport = { os: "windows" | "macos"; unsupported: PlatformFeature[]; devBuild?: boolean; storePackage?: boolean };

export function readPlatformSupport() {
  return invoke<PlatformSupport>("get_platform_support");
}

export async function copyMessageText(text: string): Promise<void> {
  if (!text) return;
  if (isTauri()) {
    await invoke<void>("copy_message_text", { text });
    return;
  }
  await navigator.clipboard.writeText(text);
}

export async function copyConcealedText(text: string): Promise<void> {
  if (!text) return;
  if (isTauri()) {
    await invoke<void>("copy_concealed_text", { text });
    return;
  }
  await navigator.clipboard.writeText(text);
}
