import { File } from "expo-file-system";
import * as ImagePicker from "expo-image-picker";
import { normalizePickedImageMime, readImageHeaderDimensions, type ClipboardImageMime } from "./clipboardImage.ts";
import type { Source } from "./fileTransfer.ts";
import { fileSource } from "./phoneFiles.ts";

export type PickClipboardImageResult =
  | { status: "cancelled" }
  | { status: "cameraDenied" }
  | { status: "picked"; source: Source; mime: ClipboardImageMime | null; width: number; height: number };

const HEADER_PROBE_BYTES = 65_536;

export async function pickClipboardImage(from: "library" | "camera"): Promise<PickClipboardImageResult> {
  if (from === "camera") {
    const permission = await ImagePicker.requestCameraPermissionsAsync();
    if (!permission.granted) return { status: "cameraDenied" };
  }
  const options: ImagePicker.ImagePickerOptions = {
    mediaTypes: ["images"],
    allowsMultipleSelection: false,
    quality: 0.85,
    exif: false,
    preferredAssetRepresentationMode: ImagePicker.UIImagePickerPreferredAssetRepresentationMode.Compatible,
  };
  const result = from === "camera" ? await ImagePicker.launchCameraAsync(options) : await ImagePicker.launchImageLibraryAsync(options);
  if (result.canceled || !result.assets?.length) return { status: "cancelled" };
  const asset = result.assets[0];
  const file = new File(asset.uri);
  const source = fileSource(file, asset.fileName || "photo.jpg");
  let mime = normalizePickedImageMime(asset.mimeType, asset.fileName, asset.uri);
  let width = typeof asset.width === "number" && Number.isFinite(asset.width) ? Math.round(asset.width) : 0;
  let height = typeof asset.height === "number" && Number.isFinite(asset.height) ? Math.round(asset.height) : 0;
  if ((!mime || !width || !height) && source.bytes > 0) {
    try {
      const header = await source.read(0, Math.min(source.bytes, HEADER_PROBE_BYTES));
      const parsed = readImageHeaderDimensions(header);
      if (parsed) {
        mime = parsed.mime;
        if (!width) width = parsed.width;
        if (!height) height = parsed.height;
      }
    } catch {
      source.close?.();
    } finally {
      source.close?.();
    }
  }
  return { status: "picked", source, mime, width, height };
}
