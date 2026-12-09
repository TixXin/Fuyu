import { act } from "react";
import { commands } from "../shared/settingsMocks";

export async function checkNativeOsdSettings(check: (condition: unknown, message: string) => void) {
  const row = [...document.querySelectorAll<HTMLElement>(".settings-row")]
    .find((item) => item.querySelector(".settings-row__title")?.textContent === "隐藏 Windows 原生音量与亮度弹窗");
  const toggle = row?.querySelector<HTMLInputElement>("input[type='checkbox']");
  check(Boolean(toggle) && toggle?.checked === false, "Windows native OSD suppression row appears under Volume and brightness and defaults to off");
  await act(async () => { toggle?.click(); });
  check(toggle?.checked === true && commands.includes("set_hide_native_osd"), "Enabling hideNativeOsd invokes set_hide_native_osd");
  await act(async () => { toggle?.click(); });
  check(toggle?.checked === false, "Disabling hideNativeOsd turns the switch back off");
}
