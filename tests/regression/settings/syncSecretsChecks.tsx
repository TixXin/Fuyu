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
  const encGroup = [...root.querySelectorAll<HTMLElement>(".settings-group")].find(
    (group) => group.querySelector(".settings-group__title")?.textContent === zh.encryption.groupTitle,
  );
  const cancelInitialEnable = [...(encGroup?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find(
    (btn) => btn.textContent === zh.encryption.cancelAction,
  );
  if (cancelInitialEnable) {
    await act(async () => { cancelInitialEnable.click(); });
    await settle();
  }
  const snapshotBefore = harness.getStatus();
  await act(async () => {
    await harness.emitStatus({
      phase: "needsConfirm",
      confirm: { reason: "encryptionRemoved", category: null, removed: 0, total: 0 },
      encryption: { state: "unlocked", hasLocalKey: true, keyId: "9f8e7d6c5b4a" },
    });
  });
  await settle();
  const turnOnBtn = [...(encGroup?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find(
    (btn) => btn.textContent?.includes(zh.encryption.openEnableAction),
  );
  check(
    root.querySelector(".sync-status__facts")?.textContent?.includes(zh.status.notEncrypted)
      && Boolean(turnOnBtn)
      && !turnOnBtn?.disabled,
    "When encryption information is missing while sync stays connected, status shows not encrypted and End-to-end encryption offers Turn on",
  );
  await act(async () => { turnOnBtn?.click(); });
  await settle();
  check(Boolean(encGroup?.querySelector("#sync-enc-passphrase")), "Clicking Turn on opens the passphrase setup form");
  await act(async () => {
    await harness.emitStatus(snapshotBefore);
  });
  await settle();
}
