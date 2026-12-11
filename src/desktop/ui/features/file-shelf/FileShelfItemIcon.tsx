import { useEffect, useState } from "react";
import { File, FileArchive, FileAudio, FileImage, FileText, FileVideo, Folder, type LucideIcon } from "lucide-react";
import { getFileShelfThumbnail } from "./api";
import { getFileKind, type FileKind } from "./fileShelf";

const KIND_ICONS: Record<FileKind, LucideIcon> = {
  folder: Folder,
  image: FileImage,
  video: FileVideo,
  audio: FileAudio,
  archive: FileArchive,
  text: FileText,
  file: File,
};

export function FileShelfItemIcon({
  id,
  name,
  isDir,
  available,
  variant = "row",
}: {
  id: string;
  name: string;
  isDir: boolean;
  available: boolean;
  variant?: "row" | "tile";
}) {
  const kind = getFileKind(name, isDir);
  const [thumbnail, setThumbnail] = useState<string | null>(null);
  const Icon = KIND_ICONS[kind];

  useEffect(() => {
    if (kind !== "image" || !available) {
      setThumbnail(null);
      return;
    }
    let didCancel = false;
    void getFileShelfThumbnail(id)
      .then((url) => {
        if (!didCancel) setThumbnail(url);
      })
      .catch(() => {
      });
    return () => {
      didCancel = true;
    };
  }, [available, id, kind]);

  return (
    <span className={`${variant === "tile" ? "shelf-tile__preview" : "island-list-row__lead"} shelf-item__icon shelf-item__icon--${kind}`} aria-hidden="true">
      {thumbnail ? <img src={thumbnail} alt="" draggable={false} /> : <Icon size={variant === "tile" ? 30 : 16} strokeWidth={variant === "tile" ? 1.6 : 1.9} />}
    </span>
  );
}
