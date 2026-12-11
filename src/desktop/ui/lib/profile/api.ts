import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type { FuyuProfile } from "./plan.ts";

export const PROFILE_OPEN_EVENT = "profile-open-requested";
export const PROFILE_FILE_EXTENSIONS = ["fuyu-profile", "json"];

export type PendingProfile = { source: "file" | "url"; label: string; profile: FuyuProfile };

export function exportProfile() {
  return invoke<string>("export_profile");
}

export function parseProfile(text: string) {
  return invoke<FuyuProfile>("parse_profile", { text });
}

export function openProfileFile(path: string) {
  return invoke<void>("open_profile_file", { path });
}

export function takePendingProfile() {
  return invoke<PendingProfile | null>("take_pending_profile");
}

export function onProfileOpenRequested(listener: () => void): Promise<UnlistenFn> {
  return listen(PROFILE_OPEN_EVENT, () => listener());
}

export async function pickProfileFile(title: string): Promise<string | null> {
  const picked = await open({ title, multiple: false, directory: false, filters: [{ name: "Fuyu profile", extensions: PROFILE_FILE_EXTENSIONS }] });
  return typeof picked === "string" ? picked : null;
}
