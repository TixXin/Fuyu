import { requireOptionalNativeModule } from "expo";
import { File } from "expo-file-system";
import type { ImageManipulator } from "expo-image-manipulator";
import * as ImagePicker from "expo-image-picker";
import { pickedFileName } from "./pickedFileName.ts";
import { createExpoImageResizer } from "./sessionAttachmentResize.ts";
import {
  ATTACHMENT_IMAGE_JPEG_QUALITY,
  classifyPickerError,
  isImageAttachment,
  preparePickedAttachment,
  type DraftAttachment,
} from "./sessionAttachments.ts";

export type PickAttachmentResult =
  | { status: "cancelled" }
  | { status: "photoDenied" }
  | { status: "cameraDenied" }
  | { status: "cameraUnavailable" }
  | { status: "failed" }
  | { status: "picked"; items: DraftAttachment[] };

function nextDraftId(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(8));
  return `draft-${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

function nameFromUri(uri: string, fallback: string): string {
  try {
    const leaf = decodeURIComponent(uri.split(/[?#]/)[0].split("/").pop() ?? "");
    return leaf || fallback;
  } catch {
    return fallback;
  }
}

function readFileBytes(uri: string): number | null {
  try {
    const file = new File(uri);
    const size = file.size;
    return typeof size === "number" && Number.isInteger(size) && size >= 0 ? size : null;
  } catch {
    return null;
  }
}

function deleteTempFile(uri: string): void {
  try {
    const file = new File(uri);
    if (file.exists) file.delete();
  } catch {
    return;
  }
}

function readAssetBytes(fileSize: number | null | undefined, uri: string): number {
  if (typeof fileSize === "number" && Number.isInteger(fileSize) && fileSize >= 0) return fileSize;
  return readFileBytes(uri) ?? -1;
}

type NativeManipulator = typeof ImageManipulator;

const nativeResizer = createExpoImageResizer({
  getModule: () => {
    const mod = requireOptionalNativeModule<NativeManipulator>("ExpoImageManipulator");
    if (!mod || typeof mod.manipulate !== "function") return null;
    return {
      manipulate: (source, options) => mod.manipulate(source as Parameters<NativeManipulator["manipulate"]>[0], options),
    };
  },
  readFileBytes,
  deleteFile: deleteTempFile,
});

async function prepareDrafts(drafts: readonly DraftAttachment[], maxBytes?: number): Promise<DraftAttachment[]> {
  const out: DraftAttachment[] = [];
  for (const draft of drafts) {
    out.push(
      await preparePickedAttachment(draft, nativeResizer, {
        maxBytes,
        cleanupUri: deleteTempFile,
      }),
    );
  }
  return out;
}

function assetToDraft(asset: ImagePicker.ImagePickerAsset, fallbackName: string): DraftAttachment {
  const name = asset.fileName || nameFromUri(asset.uri, fallbackName);
  const mime = asset.mimeType || "image/jpeg";
  const bytes = readAssetBytes(asset.fileSize, asset.uri);
  return {
    id: nextDraftId(),
    uri: asset.uri,
    name,
    bytes,
    mime,
    kind: "image",
    ...(typeof asset.width === "number" && asset.width > 0 ? { width: Math.round(asset.width) } : {}),
    ...(typeof asset.height === "number" && asset.height > 0 ? { height: Math.round(asset.height) } : {}),
  };
}

export async function pickAttachmentsFromAlbum(limit: number, maxBytes?: number): Promise<PickAttachmentResult> {
  try {
    const permission = await ImagePicker.requestMediaLibraryPermissionsAsync();
    if (!permission.granted) return { status: "photoDenied" };
    const result = await ImagePicker.launchImageLibraryAsync({
      mediaTypes: ["images"],
      allowsMultipleSelection: true,
      selectionLimit: Math.max(1, limit),
      quality: ATTACHMENT_IMAGE_JPEG_QUALITY,
      exif: false,
      preferredAssetRepresentationMode: ImagePicker.UIImagePickerPreferredAssetRepresentationMode.Compatible,
    });
    if (result.canceled || !result.assets?.length) return { status: "cancelled" };
    const drafts = result.assets.map((asset) => assetToDraft(asset, "photo.jpg"));
    return { status: "picked", items: await prepareDrafts(drafts, maxBytes) };
  } catch (error) {
    return { status: classifyPickerError("album", error) };
  }
}

export async function pickAttachmentFromCamera(maxBytes?: number): Promise<PickAttachmentResult> {
  try {
    const permission = await ImagePicker.requestCameraPermissionsAsync();
    if (!permission.granted) return { status: "cameraDenied" };
    const result = await ImagePicker.launchCameraAsync({
      mediaTypes: ["images"],
      allowsMultipleSelection: false,
      quality: ATTACHMENT_IMAGE_JPEG_QUALITY,
      exif: false,
      preferredAssetRepresentationMode: ImagePicker.UIImagePickerPreferredAssetRepresentationMode.Compatible,
    });
    if (result.canceled || !result.assets?.length) return { status: "cancelled" };
    const drafts = [assetToDraft(result.assets[0], "camera.jpg")];
    return { status: "picked", items: await prepareDrafts(drafts, maxBytes) };
  } catch (error) {
    return { status: classifyPickerError("camera", error) };
  }
}

export async function pickAttachmentsFromFiles(maxBytes?: number): Promise<PickAttachmentResult> {
  try {
    const result = await File.pickFileAsync({ multipleFiles: true });
    if (result.canceled || !result.result?.length) return { status: "cancelled" };
    const drafts: DraftAttachment[] = result.result.map((file) => {
      const name = pickedFileName(file);
      const mime = file.type || "application/octet-stream";
      const kind = isImageAttachment(mime, name, file.uri) ? "image" : "file";
      const size = typeof file.size === "number" && Number.isInteger(file.size) && file.size >= 0 ? file.size : -1;
      return {
        id: nextDraftId(),
        uri: file.uri,
        name,
        bytes: size,
        mime,
        kind,
      };
    });
    return { status: "picked", items: await prepareDrafts(drafts, maxBytes) };
  } catch (error) {
    return { status: classifyPickerError("file", error) };
  }
}
