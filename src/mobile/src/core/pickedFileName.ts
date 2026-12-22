import { fuyuPush } from "./pushNative.ts";

export function pickedFileName(file: { uri: string; name: string }): string {
  if (file.uri.startsWith("content:")) {
    try {
      const shown = fuyuPush?.displayName?.(file.uri)?.trim();
      if (shown) return shown;
    } catch {
      return file.name || "file";
    }
  }
  return file.name || "file";
}
