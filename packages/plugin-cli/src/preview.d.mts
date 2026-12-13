import type { ViewSurfaceId } from "@fuyu/plugin-view";
import type { Issue } from "./index.mjs";

export type PreviewTheme = "dark" | "light";
export type PreviewLocale = "zh-CN" | "en";
export type PreviewSurface = ViewSurfaceId;

export interface PreviewOptions {
  /** Where to write the page; `build/preview.html` in the plugin by default. */
  out?: string;
  /** Draw only this theme; both by default. */
  theme?: PreviewTheme;
  /** Draw only this language; both by default. */
  locale?: PreviewLocale;
  /** Initial target renderer surface for `fuyu-view/v1` declarative previews. */
  surface?: PreviewSurface;
  /** Also save each view as `<page name>-<theme>-<locale>.png`. Needs Chrome, Edge or Chromium on this machine. */
  png?: boolean;
  /** Open the page in the default browser. */
  open?: boolean;
  /** Show the official mark. Defaults to whether the package name is in the @fuyu scope. */
  official?: boolean;
  /**
   * Leave out the frame that runs the plugin's window code on `shots/sample.ts` (collapsed items, alerts, notices, island
   * pages and settings sections); it is in by default when the plugin has an island or a settings part.
   */
  island?: boolean;
  env?: Record<string, string | undefined>;
  appKey?: string;
}

export interface PreviewResult {
  dir: string;
  file: string;
  stages: { theme: PreviewTheme; locale: PreviewLocale }[];
  images: { file: string; theme: PreviewTheme; locale: PreviewLocale }[];
  /** Files the page could not show (a missing icon or screenshot). */
  warnings: Issue[];
  /** What the listing checks of `fuyu-plugin check` say about this plugin. */
  listing: Issue[];
  /** Whether the page has the island or settings part running on the sample. */
  island: boolean;
  /** Active `fuyu-view/v1` target surface shown in the declarative view switcher. */
  surface: PreviewSurface;
}

export interface PreviewServer {
  /** `http://127.0.0.1:<port>/`, the page; it reloads itself when the plugin changes. */
  url: string;
  readonly current: { html: string; warnings: Issue[]; listing: Issue[]; island: boolean };
  close(): Promise<void>;
}

export declare const DEFAULT_PREVIEW_FILE: "build/preview.html";
export declare const PREVIEW_THEMES: readonly PreviewTheme[];
export declare const PREVIEW_LOCALES: readonly PreviewLocale[];
export declare const PREVIEW_SURFACES: readonly PreviewSurface[];
/**
 * Draw the plugin's market card and detail page from its manifest, icon, screenshots and README, in
 * one self-contained HTML file. An approximation: the styles are the market's own, the markup is
 * rebuilt, and what only the market knows (size, dates, likes, permissions, versions) is left out.
 * Above them, the plugin's collapsed items, alerts, notices, island pages and settings sections run in a
 * sandboxed frame with the sample in `shots/sample.ts` answering their host and service calls, with
 * switches for dark or light, Chinese or English, wide or narrow.
 */
export declare function preview(dir: string, options?: PreviewOptions): Promise<PreviewResult>;
/** Serve the preview on 127.0.0.1 and rebuild it whenever the plugin's sources, sample, assets or README change. */
export declare function servePreview(dir: string, options?: Omit<PreviewOptions, "out" | "png" | "open"> & { port?: number; debounceMs?: number; onRebuild?: (current: PreviewServer["current"]) => void; onError?: (error: unknown) => void }): Promise<PreviewServer>;
