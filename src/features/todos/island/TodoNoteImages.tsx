import { useEffect, useState } from "react";
import { ImageOff, LoaderCircle, X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { setBoundedMap, touchBoundedMap } from "../../../lib/boundedCache";
import { pinNoteImage, readNoteImage } from "../api";
import { noteImagePaths } from "../noteImages.ts";
import "./TodoNoteImages.css";

const NOTE_IMAGE_CACHE_LIMIT = 120;
const cache = new Map<string, string | null>();

export function primeNoteImageCache(path: string, thumbnail: string | null) {
  if (path) setBoundedMap(cache, path, thumbnail, NOTE_IMAGE_CACHE_LIMIT);
}

export function forgetNoteImageCache(path: string) {
  if (path) cache.delete(path);
}

function NoteImage({ path, onRemove }: { path: string; onRemove?: (path: string) => void }) {
  const t = useTranslation().todoIsland;
  const [src, setSrc] = useState<string | null | undefined>(() => touchBoundedMap(cache, path));

  useEffect(() => {
    if (cache.has(path)) {
      setSrc(touchBoundedMap(cache, path));
      return;
    }
    let live = true;
    readNoteImage(path).then(
      (image) => {
        setBoundedMap(cache, path, image, NOTE_IMAGE_CACHE_LIMIT);
        if (live) setSrc(image);
      },
      () => live && setSrc(null),
    );
    return () => {
      live = false;
    };
  }, [path]);

  const item = src === null ? (
    <span className="todo-note-images__item todo-note-images__item--gone" title={t.noteImageGone}>
      <ImageOff size={14} aria-hidden="true" />
    </span>
  ) : (
    <button
      type="button"
      className="todo-note-images__item"
      title={t.noteImagePin}
      aria-label={t.noteImagePin}
      onClick={() => void pinNoteImage(path).catch(() => undefined)}
    >
      {src && <img src={src} alt="" draggable={false} />}
    </button>
  );

  if (!onRemove) return item;
  return (
    <span className="todo-note-images__cell">
      {item}
      <button
        type="button"
        className="todo-note-images__remove"
        title={t.removeNoteImage}
        aria-label={t.removeNoteImage}
        onClick={() => onRemove(path)}
      >
        <X size={10} strokeWidth={2.4} aria-hidden="true" />
      </button>
    </span>
  );
}

export function TodoNoteImageStrip({
  paths,
  reading = false,
  error = null,
  onRemove,
  onSplit,
}: {
  paths: readonly string[];
  reading?: boolean;
  error?: string | null;
  onRemove?: (path: string) => void;
  onSplit?: () => void;
}) {
  const t = useTranslation().todoIsland;
  if (paths.length === 0 && !reading && !error) return null;
  return (
    <div className="todo-note-images">
      {paths.map((path) => (
        <NoteImage key={path} path={path} onRemove={onRemove} />
      ))}
      {reading && (
        <span className="todo-note-images__status" role="status">
          <LoaderCircle size={12} strokeWidth={2.2} aria-hidden="true" />
          <span>{t.readingImageText}</span>
        </span>
      )}
      {!reading && onSplit && paths.length >= 2 && (
        <button type="button" className="todo-note-images__split" onClick={onSplit}>
          {t.splitImagesToTasks(paths.length)}
        </button>
      )}
      {error && (
        <span className="todo-note-images__error" role="alert">
          {error}
        </span>
      )}
    </div>
  );
}

export function TodoNoteImages({
  text,
  reading = false,
  error = null,
  onRemove,
}: {
  text: string | null | undefined;
  reading?: boolean;
  error?: string | null;
  onRemove?: (path: string) => void;
}) {
  const paths = noteImagePaths(text);
  return <TodoNoteImageStrip paths={paths} reading={reading} error={error} onRemove={onRemove} />;
}
