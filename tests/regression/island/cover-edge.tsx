import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { ensureIslandBuiltins } from "../../../src/desktop/ui/windows/island/slots/builtins";
import "../../../src/desktop/ui/windows/island/IslandTopEdge.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { MusicPlayerPanel } from "../../../src/desktop/ui/features/media/MusicPlayerPanel";
import { DEFAULT_MEDIA_STATE } from "../../../src/desktop/ui/features/media/mediaState";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import { coverAccentVariables } from "../../../src/desktop/ui/features/media/useCoverColor";
import { hexToRgba } from "../../../src/desktop/ui/lib/settings/settings";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_lyrics") return null;
  if (command === "get_audio_outputs") return [];
}, { shouldMockEvents: true });

const query = new URLSearchParams(location.search);
const automated = query.has("test");
type Look = { cover: boolean; light: boolean; glass: boolean; opacity: number; pill?: boolean; media?: MediaState };
const look: Look = { cover: query.get("cover") !== "off", light: query.has("light"), glass: query.has("glass"), opacity: Number(query.get("opacity") ?? 100), pill: query.has("pill") };
if (look.pill) document.documentElement.dataset.islandForm = "pill";
const MEDIA: MediaState = { ...DEFAULT_MEDIA_STATE, available: true, title: "晴天", artist: "周杰伦", album: "叶惠美", durationMs: 269_000, positionMs: 60_000, updatedAt: Date.now(), playbackStatus: "paused" };
const events: string[] = [];

function Fixture({ cover, light, glass, opacity, pill, media = MEDIA }: Look) {
  const background = light ? "#f2f2f5" : "#2f2f37";
  const style = {
    "--collapsed-island-width": "340px", "--island-scale": 1, "--island-collapsed-scale": 1, "--island-expanded-scale": 1,
    "--expanded-island-width": "560px", "--expanded-island-height": "306px",
    "--island-background-color": background, "--island-fill": hexToRgba(background, opacity / 100),
    ...(light ? { "--island-ink-rgb": "24, 24, 30", "--task-text-color": "#1c1c1f" } : {}),
    ...(cover ? coverAccentVariables("#e0402a", background, null) : {}),
  } as CSSProperties;
  return <main className={`stage${light ? " island-light" : ""}${cover ? " cover-color" : ""}`} style={style}>
    <IslandShell
      mode="expanded" page="music" isTucked={false} isDetached={Boolean(pill)} showTitle={false}
      showCollapsedText appearanceMode={glass ? "liquidGlass" : "classic"} nativeGlassState={glass ? "css-fallback" : "disabled"}
      features={{ todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true, translation: true, calendar: true, screenshots: true } as never}
      onOpenPage={(page) => events.push(`open:${page}`)} onPageChange={(page) => events.push(`page:${page}`)} onWindowDragStart={() => {}} onCollapse={() => events.push("collapse")}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => events.push("island-settings")} onOpenTranslator={() => events.push("translator")} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <MusicPlayerPanel mediaState={media} isTrackChanging={false} commandError={null} onOpenSettings={() => events.push("music-settings")} onPlayPause={() => events.push("play-pause")} onNext={() => events.push("next")} onPrevious={() => events.push("previous")} />
    </IslandShell>
  </main>;
}

const fixture = document.getElementById("fixture")!;
const results = document.getElementById("results")!;
const root = createRoot(fixture);
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const render = async (next: Look, reset = false) => {
  if (reset) {
    await act(async () => { root.render(null); });
  }
  await act(async () => {
    root.render(<StrictMode><I18nProvider><Fixture {...next} /></I18nProvider></StrictMode>);
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
};
const click = (selector: string) => act(async () => {
  const target = document.querySelector<HTMLElement>(selector);
  if (!target) throw new Error(`Missing ${selector}`);
  target.click();
});

function glowInside() {
  const player = document.querySelector<HTMLElement>(".music-player")!;
  const glow = getComputedStyle(player, "::before");
  return glow.content !== "none" && ["top", "left", "right"].every((side) => parseFloat(glow.getPropertyValue(side)) >= 0);
}

async function runChecks() {
  try {
    await render({ cover: false, light: false, glass: false, opacity: 100 });
    check(!document.querySelector(".stage")?.classList.contains("cover-color"), "关闭封面取色时不给舞台挂 cover-color");
    check(document.querySelector(".music-player__track")?.textContent === "晴天" && document.querySelector(".music-player__artist")?.textContent?.includes("周杰伦"), "音乐页展示当前曲目名和歌手");
    check(document.querySelector<HTMLButtonElement>(".music-control-button[aria-label='上一首']")?.disabled === true && document.querySelector<HTMLButtonElement>(".music-control-button[aria-label='下一首']")?.disabled === true, "播放器不支持切歌时上一首/下一首按钮禁用");

    await render({ cover: true, light: false, glass: false, opacity: 100, media: { ...MEDIA, canNext: true, canPrevious: true } });
    events.length = 0;
    await click(".music-control-button--primary[aria-label='播放']");
    await click(".music-control-button[aria-label='上一首']");
    await click(".music-control-button[aria-label='下一首']");
    await click(".music-icon-button");
    check(events.join(",") === "play-pause,previous,next,music-settings", `音乐页播放、上一首、下一首与音乐设置按钮均响应点击（${events.join(",")}）`);

    await render({ cover: true, light: false, glass: false, opacity: 100, media: { ...MEDIA, playbackStatus: "playing", canNext: true, canPrevious: true } });
    check(Boolean(document.querySelector(".music-control-button--primary[aria-label='暂停']")), "播放态时主按钮切换为暂停");

    events.length = 0;
    const otherDot = document.querySelector<HTMLButtonElement>(".island__header .dot-button:not(.dot-button--active)");
    check(Boolean(otherDot), "展开态页头提供其他页面的切换入口");
    await act(async () => { otherDot?.click(); });
    await click(".island__header .island__collapse-target");
    await click(".island__header .island-settings-button");
    await click(".island__header .island-translate-button");
    check(
      events.some((item) => item.startsWith("page:"))
        && events.includes("collapse")
        && events.includes("island-settings")
        && events.includes("translator"),
      `岛头部切页、收起、设置、翻译按钮均可点击触发（${events.join(",")}）`,
    );

    let resetNext = true;
    for (const [label, next] of [
      ["深色", { cover: true, light: false, glass: false, opacity: 100 }],
      ["浅色", { cover: true, light: true, glass: false, opacity: 100 }],
      ["半透明", { cover: true, light: false, glass: false, opacity: 60 }],
      ["液态玻璃", { cover: true, light: false, glass: true, opacity: 100 }],
    ] as const) {
      await render(next, resetNext);
      resetNext = false;
      check(glowInside(), `${label}：封面颜色的光晕从音乐页里面画起，不越过页头和面板外框`);
    }
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

await ensureIslandBuiltins();
if (automated) await runChecks();
else {
  await render(look);
  results.textContent = "演示：展开的音乐页。参数 cover=off、light、glass、opacity=60；加 ?test=1 运行检查。";
}
