import { openProjectLink } from "../api";

export function openCommunityLink(url: string) {
  void openProjectLink(url).catch(() => window.open(url, "_blank", "noopener,noreferrer"));
}

export async function copyCommunityText(value: string) {
  await navigator.clipboard.writeText(value);
}

async function pngBlob(url: string): Promise<Blob> {
  const response = await fetch(url, { cache: "force-cache" });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const blob = await response.blob();
  if (blob.type === "image/png") return blob;
  const bitmap = await createImageBitmap(blob);
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("canvas unavailable");
  context.drawImage(bitmap, 0, 0);
  bitmap.close();
  return new Promise((resolve, reject) => canvas.toBlob((png) => (png ? resolve(png) : reject(new Error("png encode failed"))), "image/png"));
}

export async function copyCommunityImage(url: string) {
  await navigator.clipboard.write([new ClipboardItem({ "image/png": pngBlob(url) })]);
}
