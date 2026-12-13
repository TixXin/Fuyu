import type { ServiceDefinition } from "../define.mjs";
import type { CaptureDisplay, CaptureDisplays, CaptureImage, CaptureRect, CaptureTarget, CaptureTargets } from "../generated/rust.mjs";

export type { CaptureDisplay, CaptureDisplays, CaptureImage, CaptureRect, CaptureTarget, CaptureTargets } from "../generated/rust.mjs";

export type CaptureFormat = "png" | "jpeg";

export declare const CAPTURE_FORMATS: readonly CaptureFormat[];
export declare const CAPTURE_MIN_WIDTH: 64;
export declare const CAPTURE_MAX_WIDTH: 4096;
export declare const CAPTURE_MAX_RECT_SIDE: 16384;

export type CapturePermissionStatus = {
  declared: boolean;
  granted: boolean;
  osReady: boolean;
};

export type CaptureRequest = {
  displayId?: string;
  rect?: CaptureRect;
  maxWidth?: number;
  format?: CaptureFormat;
  quality?: number;
};

export type CaptureMethods = {
  /** Check whether `"capture:screen"` is declared, granted by the user in plugin details, and ready in the OS. */
  permissions(): CapturePermissionStatus;
  /** List all attached displays with geometry and scale factor. Requires `"capture:screen"` declaration and user grant. */
  displays(): CaptureDisplays;
  /** List capturable top-level window bounds without exposing window titles or sensitive contents. Requires `"capture:screen"` declaration and user grant. */
  targets(): CaptureTargets;
  /** Capture a display or screen region into a bounded PNG/JPEG data URL. Requires `"capture:screen"` declaration and user grant; rate-limited and audited. */
  capture(params?: CaptureRequest | undefined): CaptureImage;
};

export type CaptureEvents = Record<never, never>;

/** @since 0.3.18-beta.1 */
export const captureV1: ServiceDefinition<CaptureMethods, CaptureEvents, {}>;
