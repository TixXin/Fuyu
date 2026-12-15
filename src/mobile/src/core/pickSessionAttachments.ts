import { File } from "expo-file-system";
import * as ImagePicker from "expo-image-picker";
import { isImageAttachment, type DraftAttachment } from "./sessionAttachments.ts";

export type PickAttachmentResult =
  | { status: "cancelled" }
  | { status: "photoDenied" }
  | { status: "cameraDenied" }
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

function assetToDraft(asset: ImagePicker.ImagePickerAsset, fallbackName: string): DraftAttachment {
  const file = new File(asset.uri);
  const name = asset.fileName || nameFromUri(asset.uri, fallbackName);
  const mime = asset.mimeType || "image/jpeg";
  const bytes = typeof asset.fileSize === "number" && asset.fileSize >= 0 ? asset.fileSize : file.size ?? 0;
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

export async function pickAttachmentsFromAlbum(limit: number): Promise<PickAttachmentResult> {
  try {
    const permission = await ImagePicker.requestMediaLibraryPermissionsAsync();
    if (!permission.granted) return { status: "photoDenied" };
    const result = await ImagePicker.launchImageLibraryAsync({
      mediaTypes: ["images"],
      allowsMultipleSelection: true,
      selectionLimit: Math.max(1, limit),
      quality: 0.8,
      exif: false,
      preferredAssetRepresentationMode: ImagePicker.UIImagePickerPreferredAssetRepresentationMode.Compatible,
    });
    if (result.canceled || !result.assets?.length) return { status: "cancelled" };
    return { status: "picked", items: result.assets.map((asset) => assetToDraft(asset, "photo.jpg")) };
  } catch {
    return { status: "failed" };
  }
}

export async function pickAttachmentFromCamera(): Promise<PickAttachmentResult> {
  try {
    const permission = await ImagePicker.requestCameraPermissionsAsync();
    if (!permission.granted) return { status: "cameraDenied" };
    const result = await ImagePicker.launchCameraAsync({
      mediaTypes: ["images"],
      allowsMultipleSelection: false,
      quality: 0.8,
      exif: false,
      preferredAssetRepresentationMode: ImagePicker.UIImagePickerPreferredAssetRepresentationMode.Compatible,
    });
    if (result.canceled || !result.assets?.length) return { status: "cancelled" };
    return { status: "picked", items: [assetToDraft(result.assets[0], "camera.jpg")] };
  } catch {
    return { status: "failed" };
  }
}

export async function pickAttachmentsFromFiles(): Promise<PickAttachmentResult> {
  try {
    const result = await File.pickFileAsync({ multipleFiles: true });
    if (result.canceled || !result.result?.length) return { status: "cancelled" };
    const items: DraftAttachment[] = result.result.map((file) => {
      const name = file.name || nameFromUri(file.uri, "file");
      const mime = file.type || "application/octet-stream";
      const kind = isImageAttachment(mime, name, file.uri) ? "image" : "file";
      return {
        id: nextDraftId(),
        uri: file.uri,
        name,
        bytes: file.size ?? 0,
        mime,
        kind,
      };
    });
    return { status: "picked", items };
  } catch {
    return { status: "failed" };
  }
}
