import type { Issue } from "./index.mjs";

export type ShotSlot = "island.page/v1" | "island.collapsed/v1";

export interface ShotSpec {
  slot: ShotSlot;
  /** File name inside the output folder, ending in .png. */
  file: string;
  /** The item's `id` when the plugin registers more than one in the slot; the first one otherwise. */
  id?: string;
  theme?: "dark" | "light";
  locale?: "zh-CN" | "en";
  /** Size of the expanded island shell, 792 x 360 by default. */
  width?: number;
  height?: number;
}

/** What a sample's functions get to act like the host part while `fuyu-plugin preview` runs the island page. */
export interface SampleDemo {
  /** Send an event to `ctx.host.on(topic, …)` in the island, as the host part's `ctx.clients.publish` would. */
  publish(topic: string, data: unknown): void;
  /** Send an event to `ctx.services.get(definition).on(event, …)` in the island. */
  serviceEvent(service: string, event: string, data: unknown): void;
  /** Run `run` every `ms` milliseconds while the preview is open; does nothing in `shots`. Returns a function that stops it. */
  every(ms: number, run: () => void): () => void;
}

/** An answer in the sample: the data, or a function of the call's params that returns it (or a Promise of it). */
export type SampleAnswer = unknown | ((params: any, demo: SampleDemo) => unknown);

/** The default export of `shots/sample.ts`: what the island part is fed in `fuyu-plugin preview` and `fuyu-plugin shots`. */
export interface ShotsSample {
  /** The moment the page starts at: `Date.now()` and `new Date()` are frozen there in `shots` and run on from it in `preview`. */
  now?: string | number;
  host?: {
    /** Answers to `ctx.host.call(method, params)`, by method name. */
    calls?: Record<string, SampleAnswer>;
    /** Sent to `ctx.host.on(topic, …)` once the component is mounted. */
    events?: { topic: string; data: unknown }[];
  };
  /** Answers to services the island uses itself through `ctx.services.get(definition)`, by service name such as `"todos/v1"`. */
  services?: Record<string, { calls?: Record<string, SampleAnswer>; events?: { event: string; data: unknown }[] }>;
  /** Runs once the preview has mounted the island part, to keep it moving (a clock, a countdown); not called by `shots`. */
  live?: (demo: SampleDemo) => void;
  /** Which screenshots to take; by default page.png and bar.png for the slots the plugin uses. */
  shots?: ShotSpec[];
}

export interface ShotsOptions {
  /** Output folder, `screenshots/` in the plugin by default. */
  outDir?: string;
  /** A sample file to use instead of `shots/sample.*`. */
  sample?: string;
  theme?: "dark" | "light";
  locale?: "zh-CN" | "en";
  /** The cover's colour; the icon's tile colour by default. */
  color?: string;
  /** `false` skips the cover. */
  cover?: boolean;
  coverFile?: string;
  coverSize?: { width?: number; height?: number };
  /** Pixels per point: 1, 2 (default) or 3. */
  scale?: number;
  env?: Record<string, string | undefined>;
  appKey?: string;
}

export interface ShotsResult {
  dir: string;
  outDir: string;
  sample: string | null;
  files: { file: string; slot: ShotSlot; theme: "dark" | "light"; locale: string; width: number; height: number }[];
  cover: { file: string; color: string; from: string; width: number; height: number } | null;
  warnings: Issue[];
}

export declare const DEFAULT_SHOTS_DIR: "screenshots";
export declare const DEFAULT_COVER_FILE: "cover.png";
export declare const DEFAULT_COVER_SIZE: Readonly<{ width: number; height: number }>;
export declare const SHOT_SLOTS: readonly ShotSlot[];
export declare const SAMPLE_DIR: "shots";
export declare const BROWSER_ENV: "CHROME_PATH";
/**
 * Render the plugin's island page and collapsed item with its sample data in a headless Chrome, Edge or
 * Chromium, write the screenshots and compose a cover. Needs such a browser on this machine.
 */
export declare function shots(dir: string, options?: ShotsOptions): Promise<ShotsResult>;
export declare function planShots(
  listed: { items: { slot: string; id?: string }[]; shots: unknown[] | null },
  defaults?: { theme?: "dark" | "light"; locale?: "zh-CN" | "en" },
): Required<ShotSpec>[];
export declare function findSample(dir: string): string | null;
export declare function findBrowser(env?: Record<string, string | undefined>): string;
export declare function bundleShots(input: { dir: string; client: string; sample: string | null; target?: string; mode?: "shots" | "try" }): Promise<{ js: string; css: string; warnings: Issue[] }>;

/** The files of a try package: a page with no inline script or style, its script and its styles. */
export declare const TRY_PACKAGE_FILES: Readonly<{ page: "index.html"; script: "try.js"; style: "try.css" }>;
/** The Content-Security-Policy a try package is built to run under: no network, nothing inline, only its own files and data: assets. */
export declare const TRY_PACKAGE_CSP: string;
export declare function tryPackageFiles(input: { js: string; css: string; title?: string }): Record<string, string>;
/**
 * Write the try package for the market's try-before-install: the island part and `shots/sample.ts` bundled
 * like `fuyu-plugin preview` runs them, split into index.html, try.js and try.css so it runs in a sandboxed
 * frame under TRY_PACKAGE_CSP. Theme, locale and slot go in the address: `index.html#theme=light&locale=en`.
 */
export declare function tryPackage(dir: string, options?: { outDir?: string; appKey?: string }): Promise<{ dir: string; outDir: string; files: string[]; sample: string; warnings: Issue[]; csp: string }>;
