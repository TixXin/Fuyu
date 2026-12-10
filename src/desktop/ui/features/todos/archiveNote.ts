import { noteImagePaths, stripNoteImages } from "./noteImages.ts";

export function readArchiveNote(dailyNote: string | null | undefined) {
  const body = stripNoteImages(dailyNote);
  const imageCount = noteImagePaths(dailyNote).length;
  const summary = body
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .join(" · ");
  return {
    hasNote: body.length > 0 || imageCount > 0,
    body,
    summary,
    imageCount,
  };
}
