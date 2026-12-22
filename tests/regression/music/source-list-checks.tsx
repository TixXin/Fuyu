import { act } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { MusicSourceList } from "../../../src/desktop/ui/features/media/MusicSourceList";
import { until } from "../shared/pollUntil";

export async function runSourceListChecks(check: (condition: unknown, label: string) => void, unknown: string) {
  const host = document.body.appendChild(document.createElement("div"));
  const root = createRoot(host);
  const sources = [{ id: unknown, label: unknown, lastSeen: Date.now() }];
  await act(async () => root.render(
    <I18nProvider>
      <MusicSourceList sourcePriority={sources} liveSessions={[]} onReorderSource={() => {}} onRemoveSource={() => {}} />
    </I18nProvider>,
  ));
  check(await until(() => host.querySelector(".music-source-label")?.textContent === "示例播放器"), "来源列表里认不出的播放器也显示应用名，和音乐页一致");
  await act(async () => root.unmount());
  host.remove();
}
