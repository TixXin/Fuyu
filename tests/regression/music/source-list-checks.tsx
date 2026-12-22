import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { MusicSourceList } from "../../../src/desktop/ui/features/media/MusicSourceList";
import { until } from "../shared/pollUntil";

export async function runSourceListChecks(check: (condition: unknown, label: string) => void) {
  const lookups: unknown[] = [];
  mockIPC((command, payload) => {
    if (command !== "get_media_source_app") return null;
    lookups.push(payload);
    return { name: "列表播放器", icon: null };
  });
  const host = document.body.appendChild(document.createElement("div"));
  const root = createRoot(host);
  const sources = [
    { id: "spotify.exe", label: "Spotify", lastSeen: Date.now() },
    { id: "com.example.listed", label: "com.example.listed", lastSeen: Date.now() },
  ];
  await act(async () => root.render(
    <I18nProvider>
      <MusicSourceList sourcePriority={sources} liveSessions={[]} onReorderSource={() => {}} onRemoveSource={() => {}} />
    </I18nProvider>,
  ));
  const names = () => [...host.querySelectorAll(".music-source-label")].map((node) => node.textContent);
  check(await until(() => names()[1] === "列表播放器"), "来源列表里认不出的播放器也显示应用名，和音乐页一致");
  check(JSON.stringify(lookups) === JSON.stringify([{ source: "com.example.listed", icon: false }]), "来源列表只查认不出名字的播放器，而且不要图标");
  const steps = [...host.querySelectorAll(".music-source-step")].map((node) => node.getAttribute("aria-label") ?? "");
  check(steps.length === 4 && steps.slice(2).every((label) => label.includes("列表播放器")), "排序按钮的读屏名称用同一个应用名");
  await act(async () => root.unmount());
  host.remove();
}
