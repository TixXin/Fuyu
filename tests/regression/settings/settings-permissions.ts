import { act } from "react";
import { PERMISSION_RECHECK_KEY } from "../../../src/desktop/ui/lib/system-permissions/storage.ts";
import { mockSystemPermissions } from "../shared/systemPermissionsMock";
import { until } from "../shared/pollUntil";

type Check = (condition: unknown, message: string) => void;
type Helpers = {
  openPage: (category: "general" | "generalNetwork") => Promise<void>;
  settingRow: (title: string) => HTMLElement | undefined;
  commands: string[];
};

const flush = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 25)); });

export async function checkSystemPermissions(check: Check, { openPage, settingRow, commands }: Helpers) {
  localStorage.removeItem(PERMISSION_RECHECK_KEY);
  mockSystemPermissions.requests.length = 0;
  mockSystemPermissions.opens.length = 0;
  mockSystemPermissions.list = [
    { kind: "accessibility", granted: false },
    { kind: "screenRecording", granted: false },
  ];

  try {
    await openPage("generalNetwork");
    await openPage("general");
    await until(() => Boolean(settingRow("辅助功能") && settingRow("屏幕录制")), 3000);

    const rowOf = (title: string) => settingRow(title)!;
    const descOf = (title: string) => rowOf(title).querySelector(".settings-row__description")?.textContent ?? "";
    const btnOf = (title: string) => rowOf(title).querySelector<HTMLButtonElement>(".settings-link-button");

    check(descOf("辅助功能") === "未允许" && btnOf("辅助功能")?.textContent === "去允许", "Accessibility starts as Not allowed with Allow");
    check(descOf("屏幕录制") === "未允许" && btnOf("屏幕录制")?.textContent === "去允许", "Screen recording starts as Not allowed with Allow");

    await act(async () => { btnOf("辅助功能")?.click(); });
    await flush();
    check(
      mockSystemPermissions.requests.join() === "accessibility"
        && descOf("辅助功能").includes("−")
        && descOf("辅助功能").includes("重新添加")
        && btnOf("辅助功能")?.textContent === "再打开设置",
      "Accessibility shows stale-entry removal guidance after clicking Allow when still denied",
    );

    await act(async () => { btnOf("辅助功能")?.click(); });
    await flush();
    check(
      mockSystemPermissions.requests.join() === "accessibility"
        && mockSystemPermissions.opens.join() === "accessibility",
      "Clicking Open Settings again opens Privacy Settings directly without re-prompting",
    );

    await act(async () => { btnOf("屏幕录制")?.click(); });
    await flush();
    check(
      mockSystemPermissions.requests.join() === "accessibility,screenRecording"
        && descOf("屏幕录制") === "打开开关后，重开浮屿才生效"
        && btnOf("屏幕录制")?.textContent === "重开浮屿",
      "Screen recording asks to restart Fuyu after the first Allow click",
    );

    const restartsBefore = commands.filter((cmd) => cmd === "restart_island").length;
    await act(async () => { btnOf("屏幕录制")?.click(); });
    await flush();
    check(
      commands.filter((cmd) => cmd === "restart_island").length === restartsBefore + 1
        && localStorage.getItem(PERMISSION_RECHECK_KEY) === '["screenRecording"]',
      "Clicking Restart Fuyu persists the screen recording recheck marker",
    );

    await openPage("generalNetwork");
    await openPage("general");
    await until(() => Boolean(settingRow("屏幕录制")), 3000);
    check(
      descOf("屏幕录制").includes("重开后仍未允许")
        && descOf("屏幕录制").includes("−")
        && btnOf("屏幕录制")?.textContent === "再打开设置",
      "After restart, still-denied screen recording shows stale-entry removal guidance",
    );

    const group = [...document.querySelectorAll<HTMLElement>(".settings-group")].find(
      (node) => node.querySelector(".settings-group__title")?.textContent === "系统权限",
    )!;
    const prevWidth = group.style.width;
    group.style.width = "320px";
    check(
      [...group.querySelectorAll<HTMLElement>(".settings-row")].every((row) => row.scrollWidth <= row.clientWidth + 1),
      "Permission guidance rows do not overflow horizontally at narrow width",
    );
    group.style.width = prevWidth;

    const footnoteToggle = group.querySelector<HTMLButtonElement>(".settings-footnote__toggle");
    await act(async () => { footnoteToggle?.click(); });
    check(Boolean(group.querySelector(".settings-footnote")?.textContent?.includes("tccutil reset")), "Permissions footer learn-more includes manual tccutil reset instructions");

    await act(async () => { btnOf("屏幕录制")?.click(); });
    await flush();
    check(
      mockSystemPermissions.opens.join() === "accessibility,screenRecording"
        && mockSystemPermissions.requests.join() === "accessibility,screenRecording"
        && btnOf("屏幕录制")?.textContent === "重开浮屿",
      "Re-opening screen recording settings skips re-prompting and offers Restart Fuyu again",
    );

    mockSystemPermissions.list = [
      { kind: "accessibility", granted: true },
      { kind: "screenRecording", granted: true },
    ];
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    await until(() => descOf("辅助功能") === "已允许" && descOf("屏幕录制") === "已允许", 3000);
    check(
      !btnOf("辅助功能") && !btnOf("屏幕录制") && localStorage.getItem(PERMISSION_RECHECK_KEY) === null,
      "Once granted, both rows clear guidance and remove the recheck storage key",
    );
  } finally {
    mockSystemPermissions.list = [];
    localStorage.removeItem(PERMISSION_RECHECK_KEY);
    await openPage("generalNetwork");
    await openPage("general");
    await until(() => !settingRow("辅助功能"), 3000);
  }
}
