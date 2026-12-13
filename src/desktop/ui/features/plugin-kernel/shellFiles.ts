import {
  islandDropGateway,
  type DroppedFilesRequest,
  type DroppedHtmlPayload,
} from "./islandDropGateway.ts";

export type { DroppedFilesRequest, DroppedHtmlPayload } from "./islandDropGateway.ts";

export type DroppedFilesListener = (paths: string[]) => void;

export function submitDroppedFiles(paths: readonly string[]) {
  islandDropGateway.submitFiles(paths);
}

export function onDroppedFiles(listener: DroppedFilesListener): () => void {
  return islandDropGateway.onFileDrop((request) => listener([...request.paths]));
}

export function onDroppedFilesRequest(listener: (request: DroppedFilesRequest) => void): () => void {
  return islandDropGateway.onFileDrop(listener);
}

export function onDroppedContent(listener: (payload: DroppedHtmlPayload) => void): () => void {
  return islandDropGateway.onContentDrop(listener);
}

export function setHasPluginFileHandlers(has: boolean): void {
  islandDropGateway.setHasPluginFileHandlers(has);
}
