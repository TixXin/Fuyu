import { act } from "react";

type Check = (condition: unknown, message: string) => void;
type Helpers = {
  settingRow: (title: string) => HTMLElement | undefined;
  commands: string[];
};

const flush = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 20)); });

export async function checkGithubMirrors(check: Check, { settingRow, commands }: Helpers) {
  await flush();
  const group = [...document.querySelectorAll<HTMLElement>(".settings-group")].find(
    (item) => item.querySelector(".settings-group__title")?.textContent === "GitHub 加速",
  );
  const enableSwitch = () => settingRow("启用 GitHub 加速")?.querySelector<HTMLInputElement>("input");
  const modeButton = (label: string) =>
    [...(settingRow("选站方式")?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === label);
  const probeButton = () => group?.querySelector<HTMLButtonElement>(".settings-group__header .settings-link-button");

  check(
    Boolean(group) &&
      enableSwitch()?.checked === true &&
      modeButton("自动择优")?.getAttribute("aria-pressed") === "true" &&
      !commands.includes("probe_github_mirrors"),
    "GitHub acceleration starts enabled in Auto mode and never probes on mount",
  );

  await act(async () => { probeButton()?.click(); });
  await flush();
  const firstSiteAfterProbe = group?.querySelector<HTMLElement>(".github-mirrors__item")?.dataset.siteId;
  check(
    commands.includes("probe_github_mirrors") &&
      firstSiteAfterProbe === "gh-proxy.org" &&
      Boolean(group?.textContent?.includes("68 ms")) &&
      Boolean(group?.textContent?.includes("超时")),
    "One-click speed test probes sites, ranks fastest first, and renders millisecond latency and timeout states",
  );

  await act(async () => { modeButton("固定站点")?.click(); });
  await flush();
  check(
    modeButton("固定站点")?.getAttribute("aria-pressed") === "true" && Boolean(settingRow("固定站点")),
    "Switching to Fixed mirror mode reveals the preferred site selector",
  );

  await act(async () => { enableSwitch()?.click(); });
  await flush();
  check(
    enableSwitch()?.checked === false && !settingRow("选站方式") && !probeButton(),
    "Turning GitHub acceleration off hides mirror strategy and probe controls",
  );

  await act(async () => { enableSwitch()?.click(); });
  await flush();
  await act(async () => { modeButton("自动择优")?.click(); });
  await flush();
}
