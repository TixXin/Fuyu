import { act } from "react";
import { TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import type { installSyncSettingsMocks } from "./syncSettingsMocks";

type Tools = {
  check: (condition: unknown, message: string) => void;
  settle: () => Promise<void>;
  harness: ReturnType<typeof installSyncSettingsMocks>;
};

export async function checkPluginSecretsTile(root: HTMLElement, { check, settle, harness }: Tools) {
  const zh = TRANSLATIONS["zh-CN"].sync;
  const secretsTile = () => [...root.querySelectorAll<HTMLElement>(".sync-tile")].find((tile) => tile.textContent?.includes(zh.categories.items.pluginSecrets.title));
  const toggle = async () => {
    await act(async () => { secretsTile()?.querySelector<HTMLInputElement>("input[type='checkbox']")?.click(); });
    await settle();
  };
  const setEncryption = async (state: "unlocked" | "off") => {
    await act(async () => {
      await harness.emitStatus({ encryption: { hasLocalKey: false, keyId: null, ...harness.getStatus().encryption, state } });
    });
    await settle();
  };
  check(
    secretsTile()?.querySelector<HTMLInputElement>("input[type='checkbox']")?.disabled === true
      && secretsTile()?.querySelector(".sync-tile__note")?.textContent === zh.categories.needsEncryption,
    "Plugin secrets cannot be ticked until end-to-end encryption is on, and the tile says why",
  );
  await setEncryption("unlocked");
  await toggle();
  check(
    ([...harness.calls].reverse().find((call) => call.command === "set_sync_config")?.args.categories as string[] | undefined)?.slice(-1)[0] === "pluginSecrets"
      && !secretsTile()?.querySelector(".sync-tile__note"),
    "With encryption unlocked, ticking plugin secrets sends it to set_sync_config",
  );
  await toggle();
  await setEncryption("off");
}
