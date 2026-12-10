import { act, StrictMode } from "react";
import type { Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import { MusicPlayerPanel } from "../../../src/desktop/ui/features/media/MusicPlayerPanel";
import { LevelsWidget } from "../../../src/desktop/ui/features/system-levels/plugin/levelsWidget";
import { AUDIO_OUTPUTS_CHANGED_EVENT } from "../../../src/desktop/ui/lib/audio-outputs/api";
import type { AudioOutputDevice } from "../../../src/desktop/ui/lib/audio-outputs/model.ts";
import { until } from "../shared/pollUntil";

export const INITIAL_MOCK_AUDIO_OUTPUTS: AudioOutputDevice[] = [
  { id: "dev-headphones", name: "Headphones (Realtek)", kind: "headphones", isDefault: true },
  { id: "dev-bt", name: "WH-1000XM5 Stereo", kind: "bluetooth", isDefault: false },
  { id: "dev-monitor", name: "DELL U2723QE", kind: "monitor", isDefault: false },
];

type CheckFn = (condition: unknown, label: string) => void;

export async function runAudioOutputChecks(
  root: Root,
  fixture: HTMLElement,
  mediaState: MediaState,
  switchedIds: string[],
  resetOutputs: () => void,
  check: CheckFn,
) {
  resetOutputs();
  switchedIds.length = 0;

  await act(async () => {
    root.render(
      <StrictMode>
        <I18nProvider>
          <MusicPlayerPanel
            mediaState={mediaState}
            isTrackChanging={false}
            commandError={null}
            onOpenSettings={() => {}}
            onPlayPause={() => {}}
            onNext={() => {}}
            onPrevious={() => {}}
          />
        </I18nProvider>
      </StrictMode>,
    );
  });

  const trigger = () => document.querySelector<HTMLButtonElement>(".audio-output-picker__trigger");
  const menu = () => document.querySelector<HTMLElement>(".audio-output-picker__menu");
  const options = () => [...document.querySelectorAll<HTMLButtonElement>(".audio-output-picker__item")];

  check(
    await until(() => trigger()?.dataset.deviceKind === "headphones"),
    "音乐页右上角音频输出按钮根据当前默认设备显示耳机图标",
  );

  await act(async () => trigger()!.click());
  check(
    await until(() => Boolean(menu()) && options().length === 3),
    "点击音乐页输出按钮展开设备列表，展示全部可用输出设备",
  );
  check(
    options()[0].dataset.deviceKind === "headphones"
      && options()[0].getAttribute("aria-selected") === "true"
      && options()[1].dataset.deviceKind === "monitor"
      && options()[2].dataset.deviceKind === "bluetooth",
    "输出列表默认设备排首位、其余按名称排序，并展示耳机、显示器与蓝牙图标分类",
  );

  const btOption = options().find((item) => item.dataset.deviceId === "dev-bt")!;
  await act(async () => btOption.click());
  check(
    await until(() => !menu() && switchedIds.length === 1 && switchedIds[0] === "dev-bt" && trigger()?.dataset.deviceKind === "bluetooth"),
    "点选蓝牙设备调用 set_default_audio_output，关闭浮层并切换按钮图标为蓝牙",
  );

  await act(async () => {
    await emit(AUDIO_OUTPUTS_CHANGED_EVENT, [
      { id: "dev-monitor", name: "DELL U2723QE", kind: "monitor", isDefault: true },
      { id: "dev-bt", name: "WH-1000XM5 Stereo", kind: "bluetooth", isDefault: false },
    ]);
  });
  check(
    await until(() => trigger()?.dataset.deviceKind === "monitor"),
    "收到系统 audio-outputs-changed 事件后音乐页图标即时同步为显示器",
  );

  const prevWidth = fixture.style.width;
  fixture.style.width = "300px";
  check(fixture.scrollWidth <= fixture.clientWidth + 0.5, "音乐页带音频输出按钮在 300px 窄宽下不溢出");
  fixture.style.width = prevWidth;

  resetOutputs();
  switchedIds.length = 0;
  await act(async () => {
    root.render(
      <StrictMode>
        <I18nProvider>
          <div style={{ width: 112, height: 112, padding: 10, boxSizing: "border-box" }}>
            <LevelsWidget />
          </div>
        </I18nProvider>
      </StrictMode>,
    );
  });

  check(
    await until(() => trigger()?.dataset.variant === "widget" && trigger()?.dataset.deviceKind === "headphones"),
    "音量亮度小组件右上角提供输出设备切换按钮并显示当前设备图标",
  );

  await act(async () => trigger()!.click());
  check(
    await until(() => Boolean(menu()) && options().length === 3),
    "在音量小组件点击输出按钮弹出设备浮层且不被小组件裁切",
  );
  const monitorOption = options().find((item) => item.dataset.deviceId === "dev-monitor")!;
  await act(async () => monitorOption.click());
  check(
    await until(() => !menu() && switchedIds[0] === "dev-monitor" && trigger()?.dataset.deviceKind === "monitor"),
    "在音量小组件一键切换音频输出成功并同步当前图标",
  );
}
