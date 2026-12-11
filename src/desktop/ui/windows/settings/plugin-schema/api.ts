import { open } from "@tauri-apps/plugin-dialog";

export async function pickConfigPath(folder: boolean, title?: string) {
  const picked = await open({ directory: folder, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}
