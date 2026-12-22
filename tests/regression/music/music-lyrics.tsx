import "../../../src/desktop/ui/styles/tokens.css";
import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import { DEFAULT_MEDIA_STATE } from "../../../src/desktop/ui/features/media/mediaState";
import { MusicPlayerPanel } from "../../../src/desktop/ui/features/media/MusicPlayerPanel";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { LyricsIntro } from "../../../src/desktop/ui/features/media/lyrics/lyricsSettings";
import { useIslandLyrics } from "../../../src/desktop/ui/features/media/useIslandLyrics";
import { MediaWaveform } from "../../../src/desktop/ui/features/media/MediaWaveform";
import { coverAccentVariables, useCoverColor } from "../../../src/desktop/ui/features/media/useCoverColor";
import { contrastRatio, rgbToHex } from "../../../src/desktop/ui/features/media/coverColor";
import { runLyricsHandoffChecks } from "./lyrics-handoff-checks";
import { runSourceListChecks } from "./source-list-checks";
import { runMediaStateChecks } from "./media-state-checks";
import { INITIAL_MOCK_AUDIO_OUTPUTS, runAudioOutputChecks } from "./audio-output-checks";
import { animationsDone, until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const LRC = [
  "[ar:周杰伦]",
  "[00:01.00]故事的小黄花",
  "[00:05.00]从出生那年就飘着",
  "[00:09.00]童年的荡秋千 随记忆一直晃到现在 这一句特别特别长长到一行放不下需要省略号来收尾才行",
  "[00:13.00]",
  "[00:15.00]刮风这天",
].join("\n");
const queries: Array<Record<string, unknown>> = [];
let answered = 0;
let failBroken = true;
let audioOutputs = INITIAL_MOCK_AUDIO_OUTPUTS.map((device) => ({ ...device }));
const switchedAudioOutputs: string[] = [];
const resetAudioOutputs = () => {
  audioOutputs = INITIAL_MOCK_AUDIO_OUTPUTS.map((device) => ({ ...device }));
};
mockIPC((command, payload) => {
  if (command === "get_media_source_app") return (payload as { source: string }).source === "com.example.player" ? { name: "示例播放器", icon: null } : { name: null, icon: null };
  if (command === "get_system_levels") return { volume: 0.65, muted: false, brightness: 0.8, brightnessSettable: true };
  if (command === "get_audio_outputs") return audioOutputs.map((device) => ({ ...device }));
  if (command === "set_default_audio_output") {
    const id = String((payload as { id?: string } | undefined)?.id ?? "");
    switchedAudioOutputs.push(id);
    audioOutputs = audioOutputs.map((device) => ({ ...device, isDefault: device.id === id }));
    return audioOutputs.map((device) => ({ ...device }));
  }
  if (command !== "get_lyrics") return null;
  const query = (payload as { query: Record<string, unknown> }).query;
  queries.push(query);
  setTimeout(() => { answered += 1; });
  if (query.title === "断网") {
    if (failBroken) {
      failBroken = false;
      throw new Error("network timeout");
    }
    return { source: "lrclib", lrc: LRC };
  }
  if (query.title === "Yesterday") return { source: "kugou", lrc: ["[00:01.00]Oh I believe", "[00:05.00]in yesterday"].join("\n"), translation: "[00:01.00]哦 我相信" };
  if (query.title === "Believe") return { source: "kugou", lrc: "[00:01.00]<00:01.00>Oh <00:01.30>I <00:01.70>believe<00:03.00>\n[00:04.00]in yesterday" };
  return query.title === "晴天" ? { source: "lrclib", lrc: LRC } : null;
}, { shouldMockEvents: true });

const fixture = document.getElementById("fixture")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const root = createRoot(fixture);
const ONLINE = { lyricsFolder: "", lyricsOnline: true, lyricsOffsetMs: 0 };
const lookedUp = () => until(() => answered === queries.length);
let settingsOpened = 0;
const aligned: number[] = [];

function track(title: string, positionMs: number, playing = false): MediaState {
  return {
    ...DEFAULT_MEDIA_STATE, available: true, title, artist: "周杰伦", album: "叶惠美",
    durationMs: 269_000, positionMs, updatedAt: Date.now(), playbackStatus: playing ? "playing" : "paused",
  };
}

async function render(mediaState: MediaState, lyricsSettings: typeof ONLINE | undefined = ONLINE) {
  await act(async () => {
    root.render(
      <StrictMode><I18nProvider>
        <MusicPlayerPanel mediaState={mediaState} isTrackChanging={false} commandError={null} onOpenSettings={() => { settingsOpened += 1; }}
          onPlayPause={() => {}} onNext={() => {}} onPrevious={() => {}} lyricsSettings={lyricsSettings} onAlignLyrics={(ms) => aligned.push(ms)} />
      </I18nProvider></StrictMode>,
    );
  });
  await lookedUp();
}

function IslandLine({ mediaState, intro }: { mediaState: MediaState; intro: LyricsIntro }) {
  const settings = { ...DEFAULT_SETTINGS, musicEnabled: true, lyricsOnIsland: true, lyricsOnline: true, lyricsIntro: intro };
  const { lyricLine } = useIslandLyrics(settings, mediaState, { page: "music", barShown: true });
  return <span className="island-line" data-index={lyricLine?.index ?? ""} data-lyrics={lyricLine ? "on" : ""}>{lyricLine?.text ?? "待办"}</span>;
}

async function renderIsland(mediaState: MediaState, intro: LyricsIntro) {
  await act(async () => {
    root.render(<StrictMode><I18nProvider><IslandLine mediaState={mediaState} intro={intro} /></I18nProvider></StrictMode>);
  });
  await lookedUp();
}

function paintedCover(fills: Array<[string, number]>) {
  const canvas = document.createElement("canvas");
  canvas.width = 60;
  canvas.height = 60;
  const context = canvas.getContext("2d")!;
  let y = 0;
  for (const [fill, rows] of fills) {
    context.fillStyle = fill;
    context.fillRect(0, y, 60, rows);
    y += rows;
  }
  return canvas.toDataURL("image/png");
}

const COVERS = { dark: paintedCover([["#142850", 34], ["#050505", 20], ["#ffffff", 6]]), light: paintedCover([["#f6e7a0", 40], ["#ffffff", 20]]) };

function CoverStage({ name, withPanel }: { name: keyof typeof COVERS; withPanel?: MediaState }) {
  const color = useCoverColor(COVERS[name], true);
  return (
    <main className="stage cover-color" data-cover={name} data-color={color ?? ""} style={coverAccentVariables(color, "#000000", null)}>
      {withPanel ? <MusicPlayerPanel mediaState={withPanel} isTrackChanging={false} commandError={null} onOpenSettings={() => {}} onPlayPause={() => {}} onNext={() => {}} onPrevious={() => {}} />
        : <MediaWaveform playing={false} audioPeak={0} />}
      <span className="cover-probe" style={{ color: "var(--cover-accent)" }}>{name === "dark" ? "深色封面" : "浅色封面"}</span>
    </main>
  );
}

async function renderCovers(withPanel?: MediaState) {
  await act(async () => {
    root.render(<StrictMode><I18nProvider><CoverStage name="dark" withPanel={withPanel} /><CoverStage name="light" /></I18nProvider></StrictMode>);
  });
  await until(() => [...document.querySelectorAll<HTMLElement>("[data-cover]")].every((stage) => stage.dataset.color), 5000);
  await until(() => animationsDone(fixture));
}

const cssHex = (value: string) => rgbToHex(value.match(/[\d.]+/g)!.slice(0, 3).map(Number) as [number, number, number]);

function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const view = () => document.querySelector<HTMLElement>(".lyrics-view");
const lines = () => [...document.querySelectorAll<HTMLElement>(".lyrics-view__line")].map((line) => line.textContent);

try {
  await render(track("晴天", 6000));
  const wave = () => document.querySelector<HTMLElement>(".media-waveform")!;
  const progress = () => document.querySelector<HTMLElement>(".music-progress");
  check(view() && !wave() && progress() && view()!.getBoundingClientRect().bottom <= progress()!.getBoundingClientRect().top
    && progress()!.textContent === "0:064:29", "找到歌词时歌词在上、进度条在下（播放器报告了进度），不再显示波形");
  check(lines().join("|") === "故事的小黄花|从出生那年就飘着|童年的荡秋千 随记忆一直晃到现在 这一句特别特别长长到一行放不下需要省略号来收尾才行", "当前句在中间，上一句和下一句在两边");
  const query = queries[queries.length - 1];
  check(query.title === "晴天" && query.artist === "周杰伦" && query.album === "叶惠美" && query.durationMs === 269_000 && query.online === true, "按歌名、歌手、专辑和时长查找");
  const current = document.querySelector<HTMLElement>(".lyrics-view__line--current")!;
  check(getComputedStyle(current).fontSize === "15px" && getComputedStyle(document.querySelector(".lyrics-view__line--side")!).fontSize === "12px", "当前句更大更亮");

  await render(track("晴天", 10_000));
  const long = document.querySelector<HTMLElement>(".lyrics-view__line--current")!;
  const longBox = long.getBoundingClientRect();
  check(longBox.height > 25 && longBox.height < 42 && long.scrollHeight <= long.clientHeight + 1 && fixture.scrollWidth <= fixture.clientWidth,
    "长句换成两行完整显示，不再省略，也不撑宽面板");
  const controls = document.querySelector<HTMLElement>(".music-player__controls")!.getBoundingClientRect();
  check(controls.bottom <= document.querySelector(".music-player")!.getBoundingClientRect().bottom && progress()!.getBoundingClientRect().bottom <= controls.top,
    "长句换行后进度条和播放按钮仍完整放在面板里");

  await render(track("晴天", 13_500));
  check(lines()[1] === "♪", "间奏的空行显示音符");
  await render(track("晴天", 500));
  check(lines().join("|") === "|♪|故事的小黄花", "前奏时中间显示音符，第一句在下面等着");
  await render(track("晴天", 500), { ...ONLINE, lyricsIntro: "song" } as typeof ONLINE);
  check(lines().join("|") === "|晴天 - 周杰伦|故事的小黄花", "前奏选「歌名」时音乐页中间显示歌名，第一句在下面等着");

  const islandLine = () => document.querySelector<HTMLElement>(".island-line")!;
  await renderIsland(track("晴天", 300, true), "todo");
  check(islandLine().textContent === "待办", "前奏默认（待办）时收起的岛照常显示待办");
  await renderIsland(track("晴天", 300, true), "song");
  check(islandLine().textContent === "晴天 - 周杰伦", "前奏选「歌名」时收起的岛显示歌名 - 歌手");
  await renderIsland(track("晴天", 300, true), "note");
  check(islandLine().textContent === "♪" && islandLine().dataset.index === "-3", "前奏选「音符」时收起的岛显示音符");
  await renderIsland(track("晴天", 600, true), "note");
  check(await until(() => islandLine().textContent === "故事的小黄花" && islandLine().dataset.index === "0"), "到第一句时收起的岛切到歌词（换了 key，走淡入动画）");
  await renderIsland(track("晴天", 300), "song");
  check(islandLine().textContent === "待办", "暂停时前奏不显示歌名");
  await renderIsland(track("晴天", 13_500, true), "note");
  check(islandLine().textContent === "♪", "间奏的空白行按「前奏时显示」显示音符，不退回 Agent 标题");
  await renderIsland(track("晴天", 13_500, true), "todo");
  check(islandLine().textContent === "待办" && islandLine().dataset.lyrics === "on", "间奏选「待办」时显示待办，但仍算在放歌词，Agent 只插话不占住");
  await renderIsland({ ...track("晴天", 28_500, true), positionEstimate: "timed" }, "song");
  check(islandLine().textContent === "晴天 - 周杰伦", "最后一句过后按「前奏时显示」显示歌名");

  await render(track("晴天", 6000), { ...ONLINE, lyricsOffsetMs: 2000 });
  check(lines()[1] === "故事的小黄花", "推后 2 秒时仍显示上一句");
  await render(track("晴天", 4500, true));
  check(await until(() => lines()[1] === "从出生那年就飘着"), "播放时在两次读取之间按时间往下走");

  const before = queries.length;
  await render(track("七里香", 6000));
  check(!view() && Math.abs(wave().getBoundingClientRect().height - 64) < 1 && wave().closest(".music-player__stage") && queries.length === before + 1, "找不到歌词时歌词的位置显示波形");
  const page = document.querySelector<HTMLElement>(".music-player")!;
  check(getComputedStyle(page).backgroundImage === "none" && getComputedStyle(page).backgroundColor === "rgba(0, 0, 0, 0)" && getComputedStyle(page).boxShadow === "none",
    "音乐页直接放在岛上，没有自己的卡片底色和阴影（C17）");
  const hint = () => document.querySelector<HTMLButtonElement>(".music-player__lyrics-hint");
  const retryButton = () => document.querySelector<HTMLButtonElement>(".music-player__lyrics-retry");
  const lyricsState = () => document.querySelector<HTMLElement>(".music-player__lyrics-state");
  const panel = document.querySelector(".music-player")!.getBoundingClientRect();
  check(hint()?.textContent === "没找到歌词 · 试试中文歌词来源" && hint()!.getBoundingClientRect().left >= panel.left && hint()!.getBoundingClientRect().right <= panel.right,
    "中文歌只查了 LRCLIB 没找到时，右上角提示可以开启中文歌词来源");
  check(lyricsState()?.textContent === "未找到歌词" && retryButton()?.textContent === "重新查找" && retryButton()!.getBoundingClientRect().left >= panel.left && retryButton()!.getBoundingClientRect().right <= panel.right,
    "未找到歌词时展示状态与手动重新查找按钮且不溢出");
  const prevWidth = fixture.style.width;
  fixture.style.width = "300px";
  check(fixture.scrollWidth <= fixture.clientWidth && retryButton()!.getBoundingClientRect().right <= document.querySelector(".music-player")!.getBoundingClientRect().right + 1,
    "窄窗口下未找到歌词提示与重新查找按钮不溢出");
  fixture.style.width = prevWidth;
  settingsOpened = 0;
  await act(async () => hint()!.click());
  check(settingsOpened === 1, "点提示打开音乐设置");
  await render(track("稻香", 6000), { lyricsFolder: "", lyricsOnline: false, lyricsOffsetMs: 0 });
  check(!view() && queries.length === before + 1, "没设歌词文件夹也没开在线查找时不去查");
  check(!hint() && !retryButton(), "没开在线查找时不提示也不显示重新查找");
  await render(track("七里香", 6000), { ...ONLINE, lyricsChinese: true } as typeof ONLINE);
  check(!view() && !hint() && Boolean(retryButton()), "已经开着酷狗和网易云还找不到时不提示中文来源，但仍可手动重新查找");
  failBroken = true;
  await render(track("断网", 6000));
  check(!view() && !hint() && lyricsState()?.textContent === "歌词查询失败，稍后自动重试" && Boolean(retryButton()),
    "查询异常时区分于确认无歌词，不误弹中文源提示并展示失败重试入口");
  const beforeManualRetry = queries.length;
  await act(async () => retryButton()!.click());
  await lookedUp();
  check(queries.length === beforeManualRetry + 1 && Boolean(view()), "点重新查找后立即重查并恢复显示歌词");

  localStorage.removeItem("fuyu-lyrics-offsets");
  await render(track("Yesterday", 2000), { ...ONLINE, lyricsChinese: true } as typeof ONLINE);
  const yesterday = queries[queries.length - 1];
  check(yesterday.chinese === true && yesterday.trackId === null, "打开中文来源时一起查酷狗和网易云");
  check(lines().join("|") === "|Oh I believe|哦 我相信" && document.querySelector(".lyrics-view__line--translation"), "有翻译时，当前句下面显示翻译");
  const offsetButtons = [...document.querySelectorAll<HTMLButtonElement>(".lyrics-offset button")];
  check(offsetButtons.length === 3 && offsetButtons[1].textContent === "0s" && offsetButtons[1].disabled, "音乐页右上角有这首歌的提前、推后按钮");
  await act(async () => offsetButtons[2].click());
  await act(async () => offsetButtons[2].click());
  await act(async () => offsetButtons[2].click());
  check(offsetButtons[1].textContent === "+1.5s" && lines()[1] === "♪", "推后 1.5 秒后，2 秒时还没到第一句");
  check(JSON.parse(localStorage.getItem("fuyu-lyrics-offsets") ?? "{}")[Object.keys(JSON.parse(localStorage.getItem("fuyu-lyrics-offsets") ?? "{}"))[0]] === 1500, "这首歌的调整按歌存下来");
  await act(async () => offsetButtons[1].click());
  check(offsetButtons[1].textContent === "0s" && lines()[1] === "Oh I believe", "点中间的数字恢复为 0");
  localStorage.removeItem("fuyu-lyrics-offsets");

  await render(track("Believe", 1500));
  const words = () => [...document.querySelectorAll<HTMLElement>(".karaoke__word")];
  const fillX = (word: HTMLElement) => getComputedStyle(word).backgroundPosition.split(" ")[0];
  check(words().map((word) => word.textContent).join("|") === "Oh |I |believe" && lines()[1] === "Oh I believe" && lines()[2] === "in yesterday",
    "逐字时间的歌词按字分开，整句文字不变");
  check(parseFloat(fillX(words()[0])) === 0 && fillX(words()[2]) === "100%" && fillX(words()[1]) !== fillX(words()[0]) && fillX(words()[1]) !== "100%",
    "唱过的字亮、正在唱的字亮到一半、没唱的字暗");
  check(words().every((word) => getComputedStyle(word).animationPlayState === "paused"), "暂停时逐字填充也停住");
  await render(track("Believe", 1500, true));
  check(words().every((word) => getComputedStyle(word).animationPlayState === "running"), "播放时逐字填充往前走");
  check(await until(() => words()[2] && fillX(words()[2]) !== "100%"), "到点后下一个字开始变亮");
  await render(track("Believe", 4500));
  check(words().length === 0 && lines()[1] === "in yesterday", "没有逐字时间的句子照常整句显示");

  const untimed = (estimate: "timed" | "unsure", sourceApp: string): MediaState => ({ ...track("晴天", 6000), durationMs: 0, positionEstimate: estimate, sourceApp });
  await render(untimed("unsure", "cloudmusic.exe"));
  const estimate = () => document.querySelector<HTMLElement>(".music-player__estimate");
  const picks = () => [...document.querySelectorAll<HTMLButtonElement>(".lyrics-view__pick")];
  check(!progress() && estimate()?.textContent?.startsWith("岛屿没看到这首歌开头") && estimate()!.querySelector(".music-player__estimate-link")?.textContent === "装 InfLink-rs 精确同步",
    "估算进度且可能没对齐时提示点一句对齐；网易云还提示装 InfLink-rs");
  check(picks().length === 3 && picks()[0].getAttribute("aria-label") === "从这一句对齐歌词：故事的小黄花", "估算进度时三行歌词都能点");
  aligned.length = 0;
  await act(async () => picks()[0].click());
  check(aligned.length === 1 && aligned[0] === 1000, "点上一句，按这一句的开始时间对齐");
  await render(untimed("timed", "Spotify.exe"));
  check(estimate()?.textContent?.startsWith("播放器不报告进度") && !estimate()!.querySelector(".music-player__estimate-link"), "不是网易云时不提 InfLink-rs");
  await render(track("晴天", 6000));
  check(picks().length === 0 && !estimate(), "播放器报告进度时歌词不能点，也没有估算提示");

  const unknown = "com.example.player";
  await render({ ...track("晴天", 6000), sourceApp: unknown, activeSessionId: unknown, sessions: [{ id: unknown, label: unknown, playing: true }] });
  check(await until(() => document.querySelector(".music-player__artist")?.textContent === "周杰伦 · 示例播放器"), "认不出的播放器在音乐页和换歌提示一样显示应用名，不显示包名");

  localStorage.removeItem("fuyu-lyrics-offsets");
  localStorage.removeItem("fuyu-lyrics-source-offsets");
  const withLead = { ...ONLINE, lyricsAdaptiveLead: true } as typeof ONLINE;
  const withoutLead = { ...ONLINE, lyricsAdaptiveLead: false } as typeof ONLINE;
  await render({ ...track("晴天", 700), sourceApp: "chrome.exe" }, withoutLead);
  check(lines()[1] === "♪", "关闭人声提前量补偿时，700ms 仍在第一句（1000ms）之前");
  await render({ ...track("晴天", 700), sourceApp: "chrome.exe" }, withLead);
  check(lines()[1] === "故事的小黄花", "开启补偿时浏览器源默认提前 0.38s，700ms 已切入第一句");
  await render({ ...track("晴天", 700), sourceApp: "Spotify.exe" }, withLead);
  check(lines()[1] === "♪", "原生播放器默认提前 0.28s，700ms 仍在 1000ms 第一句之前");
  await render({ ...track("晴天", 760), sourceApp: "Spotify.exe" }, withLead);
  check(lines()[1] === "故事的小黄花", "原生播放器在 760ms 叠加 0.28s 提前量后切入第一句");

  await render({ ...track("晴天", 2000), sourceApp: "chrome.exe" }, withoutLead);
  const scopeBtn = () => document.querySelector<HTMLButtonElement>(".lyrics-offset__scope");
  const stepBtns = () => [...document.querySelectorAll<HTMLButtonElement>(".lyrics-offset__step")];
  const valBtn = () => document.querySelector<HTMLButtonElement>(".lyrics-offset__value");
  check(Boolean(scopeBtn()) && scopeBtn()!.dataset.scope === "song", "识别到播放器来源时偏移控件提供单曲/此源切换");
  await act(async () => scopeBtn()!.click());
  check(scopeBtn()!.dataset.scope === "source", "点击作用域按钮切到按播放源记忆模式");
  await act(async () => stepBtns()[1].click());
  await act(async () => stepBtns()[1].click());
  await act(async () => stepBtns()[1].click());
  check(
    valBtn()!.textContent === "+1.5s"
      && lines()[1] === "♪"
      && JSON.parse(localStorage.getItem("fuyu-lyrics-source-offsets") ?? "{}")["chrome.exe"] === 1500,
    "按播放源调整的偏移持久化到 fuyu-lyrics-source-offsets 并立即生效",
  );
  await render({ ...track("Yesterday", 2000), sourceApp: "chrome.exe" }, { ...withoutLead, lyricsChinese: true } as typeof ONLINE);
  check(lines()[1] === "♪", "同一浏览器换歌后仍沿用记住的播放源偏移");
  await render({ ...track("Yesterday", 2000), sourceApp: "Spotify.exe" }, { ...withoutLead, lyricsChinese: true } as typeof ONLINE);
  check(lines()[1] === "Oh I believe", "切到另一个播放器后不串用浏览器的偏移");
  const prevNarrow = fixture.style.width;
  fixture.style.width = "300px";
  check(fixture.scrollWidth <= fixture.clientWidth + 0.5, "带播放源切换按钮的歌词偏移控件在 300px 窄宽下不溢出");
  fixture.style.width = prevNarrow;
  localStorage.removeItem("fuyu-lyrics-source-offsets");

  await renderCovers(track("七里香", 6000));
  const stage = (name: string) => document.querySelector<HTMLElement>(`[data-cover="${name}"]`)!;
  const probe = (name: string) => cssHex(getComputedStyle(stage(name).querySelector(".cover-probe")!).color);
  check(stage("dark").dataset.color && stage("light").dataset.color && stage("dark").dataset.color !== stage("light").dataset.color, "跟随封面颜色：深色、浅色封面各取出一个主色");
  const darkHue = stage("dark").dataset.color!;
  check(parseInt(darkHue.slice(5, 7), 16) > parseInt(darkHue.slice(1, 3), 16), "深色封面取到的是蓝色，不是黑白");
  check(contrastRatio(probe("dark"), "#000000") >= 3 && contrastRatio(probe("light"), "#000000") >= 3, "取出的颜色在深色岛上对比度 ≥ 3:1");
  check(getComputedStyle(stage("dark").querySelector(".music-player")!, "::before").content !== "none", "音乐页有封面颜色的光晕");
  check(getComputedStyle(stage("dark")).transitionProperty.includes("--cover-accent-dark"), "换歌时颜色渐变");
  stage("dark").classList.add("island-light");
  stage("light").classList.add("island-light");
  check(contrastRatio(probe("dark"), "#f2f2f5") >= 3 && contrastRatio(probe("light"), "#f2f2f5") >= 3, "切到浅色岛时换成浅色岛的那一份，对比度 ≥ 3:1");
  stage("dark").classList.remove("island-light");
  stage("light").classList.remove("island-light");
  await renderCovers();
  check(cssHex(getComputedStyle(stage("light").querySelector(".media-waveform")!).color) === probe("light"), "波形用封面颜色");

  const appleApp = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
  localStorage.setItem("fuyu-settings", JSON.stringify({ lyricsAppleMusic: true }));
  await render({ ...track("晴天", 6000), sourceApp: appleApp }, { ...ONLINE, lyricsAppleMusic: true } as typeof ONLINE);
  const asked = queries.length;
  check(queries[asked - 1].sourceApp === appleApp && queries[asked - 1].appleMusic === true, "开了 Apple Music 官方歌词时，查歌词带上播放器和开关");
  await act(async () => { await emit("apple-music-token-changed", { saved: true }); });
  await lookedUp();
  check(queries.length === asked + 1 && Boolean(view()), "保存或清除 Apple Music 令牌后丢掉这首的歌词重新查");
  localStorage.removeItem("fuyu-settings");

  const lyricsPatches: string[] = [];
  await act(async () => {
    root.render(
      <StrictMode><I18nProvider>
        <MusicPlayerPanel
          mediaState={track("晴天", 6000)}
          isTrackChanging={false}
          commandError={null}
          onOpenSettings={() => {}}
          onPlayPause={() => {}}
          onNext={() => {}}
          onPrevious={() => {}}
          lyricsSettings={{ ...ONLINE, lyricsOnIsland: true, lyricsKaraoke: true, lyricsCoverColor: false, lyricsIntro: "todo" }}
          onLyricsViewChange={(patch) => { lyricsPatches.push(JSON.stringify(patch)); }}
        />
      </I18nProvider></StrictMode>,
    );
  });
  await lookedUp();
  const tuneBar = document.querySelector<HTMLElement>(".music-player__tune");
  const lyricsPill = document.querySelector<HTMLButtonElement>(".music-player__view-pill.island-view-pill");
  check(Boolean(tuneBar) && parseFloat(getComputedStyle(tuneBar!).opacity) > 0.5 && Boolean(lyricsPill), "音乐页歌词视图胶囊采用柔和常驻态，不再默认 opacity: 0 隐藏");
  await act(async () => { lyricsPill!.click(); });
  const lyricsChecks = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitemcheckbox']")];
  const lyricsRadios = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitemradio']")];
  check(lyricsChecks.length >= 3 && lyricsRadios.length === 3 && lyricsRadios[0].getAttribute("aria-checked") === "true", "音乐页歌词胶囊菜单包含显示开关与前奏单选组");
  await act(async () => { lyricsChecks[0].click(); });
  check(lyricsPatches.some((entry) => entry.includes('"lyricsOnIsland":false')) && Boolean(document.querySelector(".row-menu[role='menu']")), "音乐页歌词胶囊多组菜单点选开关即时生效并保持展开");
  await act(async () => { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });

  await runAudioOutputChecks(root, fixture, track("晴天", 6000), switchedAudioOutputs, resetAudioOutputs, check);
  await runLyricsHandoffChecks(root, track("Believe", 1000, true), check);
  await runSourceListChecks(check);
  await runMediaStateChecks(check);

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
