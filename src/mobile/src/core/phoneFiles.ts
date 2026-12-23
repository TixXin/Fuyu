import { Directory, File, FileMode, Paths, type FileHandle } from "expo-file-system";
import * as ImagePicker from "expo-image-picker";
import * as Sharing from "expo-sharing";
import { Platform } from "react-native";
import type { Sink, Source } from "./fileTransfer.ts";
import { pickedFileName } from "./pickedFileName.ts";

const INBOX = "fuyu-shelf";
const COPY_BYTES = 1024 * 1024;

function nameFromUri(uri: string, fallback: string): string {
  const last = decodeURIComponent(uri.split(/[?#]/)[0].split("/").pop() ?? "");
  return last || fallback;
}

function localName(name: string): string {
  return name.replace(/[\u0000-\u001f/\\:*?"<>|]/g, "_").replace(/^\.+/, "").slice(0, 120) || "file";
}

export function fileSource(file: File, name?: string): Source {
  let handle: FileHandle | null = null;
  return {
    name: name || file.name || nameFromUri(file.uri, "file"),
    bytes: file.size ?? 0,
    async read(offset, length) {
      handle ??= file.open(FileMode.ReadOnly);
      handle.offset = offset;
      return handle.readBytes(length);
    },
    close() {
      try {
        handle?.close();
      } catch {
        return;
      }
      handle = null;
    },
  };
}

export async function pickPhotos(): Promise<Source[]> {
  const result = await ImagePicker.launchImageLibraryAsync({
    mediaTypes: ["images", "videos"],
    allowsMultipleSelection: true,
    selectionLimit: 10,
    quality: 1,
    exif: false,
    preferredAssetRepresentationMode: ImagePicker.UIImagePickerPreferredAssetRepresentationMode.Compatible,
  });
  if (result.canceled) return [];
  return result.assets.map((asset) => fileSource(new File(asset.uri), asset.fileName || nameFromUri(asset.uri, asset.type === "video" ? "video.mov" : "photo.jpg")));
}

export async function pickFiles(): Promise<Source[]> {
  const result = await File.pickFileAsync({ multipleFiles: true });
  if (result.canceled) return [];
  return result.result.map((file) => fileSource(file, pickedFileName(file)));
}

export async function cacheSink(name: string): Promise<Sink> {
  const dir = new Directory(Paths.cache, INBOX);
  if (!dir.exists) dir.create({ intermediates: true, idempotent: true });
  const file = new File(dir, localName(name));
  if (file.exists) file.delete();
  file.create();
  const handle = file.open(FileMode.WriteOnly);
  let open = true;
  const close = () => {
    if (!open) return;
    open = false;
    handle.close();
  };
  return {
    write: (data) => handle.writeBytes(data),
    finish: async () => {
      close();
      return file.uri;
    },
    abort: () => {
      try {
        close();
        if (file.exists) file.delete();
      } catch {
        return;
      }
    },
  };
}

export function clearShelfCache(): void {
  if (Platform.OS === "web") return;
  try {
    const dir = new Directory(Paths.cache, INBOX);
    if (dir.exists) dir.delete();
  } catch {
    return;
  }
}

export async function shareFile(uri: string, name: string): Promise<void> {
  await Sharing.shareAsync(uri, { dialogTitle: name });
}

export async function previewFile(uri: string): Promise<void> {
  await new File(uri).preview();
}

export const canSaveToFolder = Platform.OS === "android";

export async function saveToFolder(uri: string, name: string): Promise<boolean> {
  const dir = await Directory.pickDirectoryAsync().catch(() => null);
  if (!dir) return false;
  const source = new File(uri);
  const target = dir.createFile(localName(name), source.type || null);
  const from = source.open(FileMode.ReadOnly);
  const to = target.open(FileMode.WriteOnly);
  try {
    for (let chunk = await from.readBytes(COPY_BYTES); chunk.length; chunk = await from.readBytes(COPY_BYTES)) await to.writeBytes(chunk);
  } finally {
    from.close();
    to.close();
  }
  return true;
}
