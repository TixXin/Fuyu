import { invoke } from "@tauri-apps/api/core";

export function hasBarkKey() {
  return invoke<boolean>("has_bark_key");
}

export function saveBarkKey(key: string) {
  return invoke<void>("save_bark_key", { key });
}

export function deleteBarkKey() {
  return invoke<void>("delete_bark_key");
}

export function sendBarkPush(server: string, title: string, body: string, group: string) {
  return invoke<void>("send_bark_push", { server, title, body, group });
}
