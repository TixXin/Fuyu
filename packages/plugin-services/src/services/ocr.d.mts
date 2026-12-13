import type { ServiceDefinition } from "../define.mjs";
import type { OcrBlock, OcrQrCode, OcrQrResult, OcrRecognizeResult } from "../generated/rust.mjs";

export type { OcrBlock, OcrQrCode, OcrQrResult, OcrRecognizeResult } from "../generated/rust.mjs";

export declare const OCR_MAX_INPUT_BYTES: 20971520;

export type OcrInput =
  | { imageDataUrl: string; path?: undefined }
  | { path: string; imageDataUrl?: undefined };

export type OcrMethods = {
  /** Run local OS OCR on a base64 `imageDataUrl` or local file `path` (restricted plugins may only pass `imageDataUrl`). Requires `"ocr:read"` in `fuyu.permissions`. */
  recognize(params: OcrInput): OcrRecognizeResult;
  /** Decode QR codes from a base64 `imageDataUrl` or local file `path` (restricted plugins may only pass `imageDataUrl`). Requires `"ocr:read"` in `fuyu.permissions`. */
  readQr(params: OcrInput): OcrQrResult;
};

export type OcrEvents = Record<never, never>;

/** @since 0.3.18-beta.1 */
export const ocrV1: ServiceDefinition<OcrMethods, OcrEvents, {}>;
