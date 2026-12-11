import type { Pattern } from "../testing/index.mjs";
import type { PluginActivity, TrayCard } from "./context.mjs";

export interface TestNotice {
  source: string;
  pluginId?: string;
  title: string;
  body: string;
  [field: string]: unknown;
}

/** What `createTestHost()` adds for Fuyu's own services: the notifications sent through `messages/v1` and the live activities. */
export interface AppTestHost {
  /** What the plugin passed to `messages/v1` `notify` (a fake that answers `{ shown: true }`, unless the test gives its own). */
  readonly notifications: TestNotice[];
  /** Returns the first notification that matches, or fails listing the ones sent. */
  expectNotified(pattern?: Pattern): TestNotice;
  /** The plugin's live activities (`ctx.activities`). */
  activities(): PluginActivity[];
  /** The card the plugin has on the tray card (`ctx.tray.card`), or `null`. A change held by the one-second rule shows up here once it is sent. */
  trayCard(): TrayCard | null;
  /** Presses a button of one of its activities, as the user would. */
  pressActivity(activity: string, button: string): Promise<void>;
}
