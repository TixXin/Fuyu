export type ImageTargetFormat = "png" | "jpg" | "webp";

export const IMAGE_TARGET_FORMATS: readonly ImageTargetFormat[] = ["png", "jpg", "webp"];

const CONVERTIBLE_IMAGE_EXTENSIONS = new Set(["png", "jpg", "jpeg", "webp", "bmp", "gif"]);

export function imageExtensionOf(name: string): string | null {
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || dot === name.length - 1) return null;
  return name.slice(dot + 1).toLowerCase();
}

export function convertibleFormatsFor(name: string, isDir: boolean): ImageTargetFormat[] {
  if (isDir) return [];
  const ext = imageExtensionOf(name);
  if (!ext || !CONVERTIBLE_IMAGE_EXTENSIONS.has(ext)) return [];
  const current: ImageTargetFormat | null =
    ext === "jpeg" || ext === "jpg" ? "jpg"
    : ext === "png" ? "png"
    : ext === "webp" ? "webp"
    : null;
  return IMAGE_TARGET_FORMATS.filter((format) => format !== current);
}

export function formatLabel(format: ImageTargetFormat): string {
  if (format === "png") return "PNG";
  if (format === "jpg") return "JPG";
  return "WebP";
}

export function canPackZip(items: readonly { missing?: boolean; unreachable?: boolean }[]): boolean {
  return items.some((item) => !item.missing && !item.unreachable);
}
