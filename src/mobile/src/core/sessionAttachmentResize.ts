import type { ImageLoadOptions, ImageResult, SaveFormat, SaveOptions } from "expo-image-manipulator";
import {
  ATTACHMENT_IMAGE_JPEG_QUALITY,
  computeScaledDimensions,
  replaceFileExtension,
  type ImageResizeInput,
  type ImageResizer,
} from "./sessionAttachments.ts";

export type ManipulatorImageLike = {
  width: number;
  height: number;
  saveAsync(options?: SaveOptions): Promise<ImageResult>;
  release?: () => void;
};

export type ManipulatorContextLike = {
  resize(size: { width?: number | null; height?: number | null }): unknown;
  renderAsync(): Promise<ManipulatorImageLike>;
  release?: () => void;
};

type ManipulateFn = (source: string | ManipulatorImageLike, options?: ImageLoadOptions) => ManipulatorContextLike;

export type ExpoResizerDeps = {
  getModule: () => { manipulate: ManipulateFn } | null;
  readFileBytes: (uri: string) => number | null;
  deleteFile?: (uri: string) => void;
};

function clampQuality(value: number | undefined): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return ATTACHMENT_IMAGE_JPEG_QUALITY;
  return Math.min(1, Math.max(0.1, value));
}

export function createExpoImageResizer(deps: ExpoResizerDeps): ImageResizer {
  return async (input: ImageResizeInput) => {
    const mod = deps.getModule();
    if (!mod) throw new Error("image manipulator unavailable");
    const maxSide = input.maxSide > 0 ? Math.round(input.maxSide) : 2048;
    const compress = clampQuality(input.quality);
    const context = mod.manipulate(input.uri, { maxWidth: maxSide, maxHeight: maxSide });
    let image: ManipulatorImageLike | null = null;
    let resizedContext: ManipulatorContextLike | null = null;
    let resizedImage: ManipulatorImageLike | null = null;
    try {
      if (input.width > 0 && input.height > 0) {
        const scaled = computeScaledDimensions(input.width, input.height, maxSide);
        if (scaled.scaled) context.resize({ width: scaled.width, height: scaled.height });
      }
      image = await context.renderAsync();
      let target = image;
      const postScaled = computeScaledDimensions(image.width, image.height, maxSide);
      if (postScaled.scaled) {
        resizedContext = mod.manipulate(image);
        resizedContext.resize({ width: postScaled.width, height: postScaled.height });
        resizedImage = await resizedContext.renderAsync();
        target = resizedImage;
      }
      const saved = await target.saveAsync({
        format: "jpeg" as SaveFormat,
        compress,
      });
      const bytes = deps.readFileBytes(saved.uri);
      if (typeof bytes !== "number" || !Number.isInteger(bytes) || bytes < 0) {
        deps.deleteFile?.(saved.uri);
        throw new Error("unable to read manipulated image size");
      }
      return {
        uri: saved.uri,
        name: replaceFileExtension(input.name, ".jpg"),
        mime: "image/jpeg",
        bytes,
        width: Math.round(saved.width),
        height: Math.round(saved.height),
      };
    } finally {
      resizedImage?.release?.();
      resizedContext?.release?.();
      image?.release?.();
      context.release?.();
    }
  };
}
