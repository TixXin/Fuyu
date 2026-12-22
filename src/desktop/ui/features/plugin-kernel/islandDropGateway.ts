export type IslandNativeDropEvent =
  | { type: "enter"; paths: string[] }
  | { type: "drop"; paths: string[] }
  | { type: "leave" };

export type FileShelfDropTarget = {
  enabled: boolean;
  expandOnDrop: boolean;
  isShelfOpen: () => boolean;
  isDraggingOut: () => boolean;
  setDropping: (dropping: boolean) => void;
  openShelf: () => void;
  restoreShelf: () => void;
  addPaths: (paths: readonly string[]) => void;
};

export type DroppedFilesRequest = {
  paths: string[];
  saveToShelf: (() => void) | null;
  shelfOpen: boolean;
};

export type DroppedHtmlPayload =
  | { kind: "text"; text: string }
  | { kind: "url"; url: string; title?: string }
  | { kind: "image"; url?: string; name: string; mime: string };

export type DropDataTransferLike = {
  types?: ArrayLike<string>;
  files?: ArrayLike<{ name: string; type: string; size?: number }>;
  getData: (format: string) => string;
};

export type DropAcceptanceInput = {
  shelfEnabled: boolean;
  shelfExpandOnDrop: boolean;
  shelfOpen: boolean;
  hasPluginHandlers: boolean;
};

export type DropDispatchDecision = "shelf-only" | "plugins-only" | "choice" | "ignore";

const MAX_DROPPED_TEXT_CHARS = 20_000;
const HTTP_URL_RE = /^https?:\/\/\S+$/i;
const IMG_SRC_RE = /<img\b[^>]*\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')/i;

export function shouldAcceptIslandFileDrop(input: DropAcceptanceInput): boolean {
  const shelfAccepts = input.shelfEnabled && (input.shelfExpandOnDrop || input.shelfOpen);
  return shelfAccepts || input.hasPluginHandlers;
}

export function shouldPreviewShelfOnEnter(input: DropAcceptanceInput): boolean {
  if (!input.shelfEnabled) return false;
  if (input.shelfOpen) return true;
  return input.shelfExpandOnDrop && !input.hasPluginHandlers;
}

export function resolveDroppedFilesDispatch(input: {
  paths: readonly string[];
  shelfEnabled: boolean;
  shelfExpandOnDrop: boolean;
  shelfOpen: boolean;
  hasMatchingPluginHandlers: boolean;
}): DropDispatchDecision {
  if (input.paths.length === 0) return "ignore";
  const shelfCanAccept = input.shelfEnabled && (input.shelfExpandOnDrop || input.shelfOpen);
  if (!input.hasMatchingPluginHandlers) {
    return shelfCanAccept ? "shelf-only" : "ignore";
  }
  return shelfCanAccept ? "choice" : "plugins-only";
}

function readTypes(transfer: DropDataTransferLike): string[] {
  const types = transfer.types;
  if (!types) return [];
  const list: string[] = [];
  for (let index = 0; index < types.length; index += 1) {
    const value = types[index];
    if (typeof value === "string") list.push(value.toLowerCase());
  }
  return list;
}

function safeGetData(transfer: DropDataTransferLike, format: string): string {
  try {
    const value = transfer.getData(format);
    return typeof value === "string" ? value : "";
  } catch {
    return "";
  }
}

function firstHttpUri(uriList: string): string | null {
  for (const rawLine of uriList.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    if (HTTP_URL_RE.test(line)) return line;
  }
  return null;
}

function imageSrcFromHtml(html: string): string | null {
  const match = IMG_SRC_RE.exec(html);
  const raw = (match?.[1] ?? match?.[2] ?? "").trim();
  if (!raw) return null;
  if (HTTP_URL_RE.test(raw) || raw.startsWith("data:image/")) return raw;
  return null;
}

function imageNameFromUrl(url: string): string {
  if (url.startsWith("data:image/")) return "image";
  try {
    const pathname = new URL(url).pathname;
    const segment = pathname.slice(pathname.lastIndexOf("/") + 1);
    return segment || "image";
  } catch {
    return "image";
  }
}

function stripHtmlTags(html: string): string {
  return html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
}

export function hasDroppableHtmlPayload(transfer: DropDataTransferLike | null | undefined): boolean {
  if (!transfer) return false;
  const types = readTypes(transfer);
  if (types.length === 0) return false;
  const hasNativeFilesOnly =
    types.includes("files") &&
    !types.includes("text/plain") &&
    !types.includes("text/uri-list") &&
    !types.includes("text/html");
  if (hasNativeFilesOnly) return false;
  return types.includes("text/plain") || types.includes("text/uri-list") || types.includes("text/html");
}

export function extractHtmlDropPayload(transfer: DropDataTransferLike | null | undefined): DroppedHtmlPayload | null {
  if (!transfer) return null;
  const types = readTypes(transfer);
  const html = safeGetData(transfer, "text/html");
  const uriList = safeGetData(transfer, "text/uri-list");
  const plain = safeGetData(transfer, "text/plain");
  const trimmedPlain = plain.trim();

  if (types.includes("files") && !html && !uriList && !trimmedPlain) {
    return null;
  }

  const files = transfer.files;
  if (files && files.length > 0 && (html || uriList)) {
    const first = files[0];
    if (first && typeof first.type === "string" && first.type.toLowerCase().startsWith("image/")) {
      const src = imageSrcFromHtml(html) ?? firstHttpUri(uriList) ?? undefined;
      return {
        kind: "image",
        ...(src ? { url: src } : {}),
        name: first.name || (src ? imageNameFromUrl(src) : "image"),
        mime: first.type.toLowerCase(),
      };
    }
  }

  if (html) {
    const src = imageSrcFromHtml(html);
    if (src && !stripHtmlTags(html) && (!trimmedPlain || trimmedPlain === src)) {
      return {
        kind: "image",
        url: src,
        name: imageNameFromUrl(src),
        mime: src.startsWith("data:image/") ? src.slice(5, src.indexOf(";") > 5 ? src.indexOf(";") : 15) : "image/*",
      };
    }
  }

  const uri = firstHttpUri(uriList);
  if (uri) {
    const title = trimmedPlain && trimmedPlain !== uri ? trimmedPlain.slice(0, 200) : undefined;
    return title ? { kind: "url", url: uri, title } : { kind: "url", url: uri };
  }

  if (trimmedPlain && HTTP_URL_RE.test(trimmedPlain)) {
    return { kind: "url", url: trimmedPlain };
  }

  if (trimmedPlain) {
    return { kind: "text", text: trimmedPlain.slice(0, MAX_DROPPED_TEXT_CHARS) };
  }

  return null;
}

export type IslandDropGateway = {
  registerShelf: (target: FileShelfDropTarget | null) => () => void;
  setHasPluginFileHandlers: (has: boolean) => void;
  isAccepted: () => boolean;
  onAcceptanceChange: (listener: (accepted: boolean) => void) => () => void;
  onFileDrop: (listener: (request: DroppedFilesRequest) => void) => () => void;
  onContentDrop: (listener: (payload: DroppedHtmlPayload) => void) => () => void;
  handleNativeEvent: (event: IslandNativeDropEvent) => void;
  handleHtmlDrop: (transfer: DropDataTransferLike | null | undefined, internalDrag?: boolean) => DroppedHtmlPayload | null;
  submitFiles: (paths: readonly string[]) => void;
};

export function createIslandDropGateway(): IslandDropGateway {
  let shelf: FileShelfDropTarget | null = null;
  let hasPluginHandlers = false;
  let previewedShelf = false;
  let lastAccepted: boolean | null = null;

  const acceptanceListeners = new Set<(accepted: boolean) => void>();
  const fileDropListeners = new Set<(request: DroppedFilesRequest) => void>();
  const contentDropListeners = new Set<(payload: DroppedHtmlPayload) => void>();

  const acceptanceInput = (): DropAcceptanceInput => ({
    shelfEnabled: shelf?.enabled === true,
    shelfExpandOnDrop: shelf?.expandOnDrop === true,
    shelfOpen: shelf?.isShelfOpen() === true,
    hasPluginHandlers,
  });

  const isAccepted = () => shouldAcceptIslandFileDrop(acceptanceInput());

  const emitAcceptance = () => {
    const next = isAccepted();
    if (next === lastAccepted) return;
    lastAccepted = next;
    for (const listener of [...acceptanceListeners]) listener(next);
  };

  const emitFiles = (request: DroppedFilesRequest) => {
    if (fileDropListeners.size === 0) {
      request.saveToShelf?.();
      return;
    }
    for (const listener of [...fileDropListeners]) listener(request);
  };

  return {
    registerShelf(target) {
      shelf = target;
      if (previewedShelf && !target?.enabled) {
        previewedShelf = false;
        target?.setDropping(false);
      }
      emitAcceptance();
      return () => {
        if (shelf === target) {
          shelf = null;
          emitAcceptance();
        }
      };
    },
    setHasPluginFileHandlers(has) {
      hasPluginHandlers = has;
      emitAcceptance();
    },
    isAccepted,
    onAcceptanceChange(listener) {
      acceptanceListeners.add(listener);
      listener(isAccepted());
      return () => {
        acceptanceListeners.delete(listener);
      };
    },
    onFileDrop(listener) {
      fileDropListeners.add(listener);
      return () => {
        fileDropListeners.delete(listener);
      };
    },
    onContentDrop(listener) {
      contentDropListeners.add(listener);
      return () => {
        contentDropListeners.delete(listener);
      };
    },
    handleNativeEvent(event) {
      if (shelf?.isDraggingOut()) return;

      if (event.type === "enter") {
        const input = acceptanceInput();
        if (!shouldAcceptIslandFileDrop(input)) return;
        if (shouldPreviewShelfOnEnter(input) && shelf) {
          previewedShelf = true;
          shelf.setDropping(true);
          if (!input.shelfOpen) shelf.openShelf();
        }
        return;
      }

      if (event.type === "leave") {
        const wasPreviewing = previewedShelf;
        previewedShelf = false;
        if (wasPreviewing && shelf) {
          shelf.setDropping(false);
          shelf.restoreShelf();
        }
        return;
      }

      const wasPreviewing = previewedShelf;
      previewedShelf = false;
      if (wasPreviewing && shelf) shelf.setDropping(false);
      if (event.paths.length === 0) return;

      const currentShelf = shelf;
      const shelfOpen = currentShelf?.isShelfOpen() === true;
      const canSave = Boolean(currentShelf && currentShelf.enabled && (currentShelf.expandOnDrop || shelfOpen));
      const droppedPaths = [...event.paths];
      const saveToShelf = canSave && currentShelf
        ? () => {
            if (!currentShelf.isShelfOpen() && currentShelf.expandOnDrop) currentShelf.openShelf();
            currentShelf.addPaths(droppedPaths);
          }
        : null;

      emitFiles({ paths: droppedPaths, saveToShelf, shelfOpen });
    },
    handleHtmlDrop(transfer, internalDrag = false) {
      if (internalDrag) return null;
      const payload = extractHtmlDropPayload(transfer);
      if (!payload) return null;
      for (const listener of [...contentDropListeners]) listener(payload);
      return payload;
    },
    submitFiles(paths) {
      if (paths.length === 0) return;
      emitFiles({ paths: [...paths], saveToShelf: null, shelfOpen: false });
    },
  };
}

export const islandDropGateway = createIslandDropGateway();
