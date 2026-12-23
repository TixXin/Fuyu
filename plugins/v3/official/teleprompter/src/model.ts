export type LineHeightMode = "compact" | "normal" | "relaxed";
export type TextAlignMode = "left" | "center";
export type VisibleLines = 3 | 4 | 5 | 6;
export type CountdownSec = 0 | 3 | 5;
export type BarStyle = "percent" | "icon" | "title";

export interface PrompterScript {
  id: string;
  title: string;
  body: string;
  updatedAt: number;
}

export interface PrompterSettings {
  speed: number;
  fontSize: number;
  lineHeight: LineHeightMode;
  visibleLines: VisibleLines;
  align: TextAlignMode;
  pauseOnHover: boolean;
  countdownSec: CountdownSec;
  loop: boolean;
  showGuide: boolean;
  showProgress: boolean;
  mirror: boolean;
  showInBar: boolean;
  barStyle: BarStyle;
}

export interface PlaybackState {
  activeId: string | null;
  playing: boolean;
  progress: number;
  revision: number;
  resumed?: boolean;
}

export type PlaybackResume = Pick<PlaybackState, "activeId" | "playing" | "progress">;

export interface StoredTeleprompter {
  scripts: PrompterScript[];
  activeId: string | null;
  settings: PrompterSettings;
  sample?: boolean;
}

export type WindowPointer = "hovering" | "inside" | "outside";

export interface TeleprompterSnapshot {
  scripts: PrompterScript[];
  settings: PrompterSettings;
  playback: PlaybackState;
  sample?: boolean;
  canPopOut?: boolean;
  windowOpen?: boolean;
  pointer?: WindowPointer;
  instance?: string;
  at: number;
}

export interface ScriptDraft {
  title?: string;
  body?: string;
}

export interface ScrollStepResult {
  positionPx: number;
  progress: number;
  reachedEnd: boolean;
}

export const MAX_SCRIPTS = 50;
export const MAX_TITLE_CHARS = 80;
export const MAX_BODY_CHARS = 20_000;

export const SPEED_MIN = 12;
export const SPEED_MAX = 120;
export const SPEED_STEP = 6;
export const SPEED_PRESETS = [20, 32, 48, 68] as const;

export const FONT_MIN = 13;
export const FONT_MAX = 24;
export const FONT_STEP = 1;
export const FONT_PRESETS = [14, 16, 18, 20, 22] as const;

export const VISIBLE_LINES_OPTIONS: readonly VisibleLines[] = [3, 4, 5, 6];
export const COUNTDOWN_OPTIONS: readonly CountdownSec[] = [0, 3, 5];

export const LINE_HEIGHT_RATIOS: Record<LineHeightMode, number> = {
  compact: 1.45,
  normal: 1.65,
  relaxed: 1.9,
};

export const METHODS = {
  snapshot: "teleprompter:get",
  add: "teleprompter:add",
  update: "teleprompter:update",
  remove: "teleprompter:remove",
  select: "teleprompter:select",
  move: "teleprompter:move",
  setSettings: "teleprompter:settings",
  setPlaying: "teleprompter:playing",
  setProgress: "teleprompter:progress",
  reset: "teleprompter:reset",
  resume: "teleprompter:resume",
  restoreSample: "teleprompter:restore-sample",
  popOut: "teleprompter:pop-out",
  popIn: "teleprompter:pop-in",
} as const;

export const TOPICS = {
  snapshot: "teleprompter:changed",
} as const;

export const DEFAULT_SETTINGS: PrompterSettings = {
  speed: 32,
  fontSize: 16,
  lineHeight: "normal",
  visibleLines: 4,
  align: "center",
  pauseOnHover: true,
  countdownSec: 0,
  loop: false,
  showGuide: true,
  showProgress: true,
  mirror: false,
  showInBar: false,
  barStyle: "percent",
};

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

export function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}

export function cleanTitle(value: unknown): string {
  if (typeof value !== "string") return "";
  return value.replace(/[\r\n]+/g, " ").trim().slice(0, MAX_TITLE_CHARS);
}

export function cleanBody(value: unknown): string {
  if (typeof value !== "string") return "";
  return value.replace(/\r\n?/g, "\n").slice(0, MAX_BODY_CHARS);
}

export function clampProgress(value: unknown): number {
  const num = Number(value);
  if (!Number.isFinite(num)) return 0;
  return clamp(num, 0, 1);
}

function pick<T extends string | number>(value: unknown, list: readonly T[], fallback: T): T {
  return list.includes(value as T) ? (value as T) : fallback;
}

export function normalizeSettings(raw: unknown, base: PrompterSettings = DEFAULT_SETTINGS): PrompterSettings {
  const rec = isRecord(raw) ? raw : {};
  const speedRaw = typeof rec.speed === "number" ? rec.speed : base.speed;
  const fontRaw = typeof rec.fontSize === "number" ? rec.fontSize : base.fontSize;
  return {
    speed: Math.round(clamp(speedRaw, SPEED_MIN, SPEED_MAX)),
    fontSize: Math.round(clamp(fontRaw, FONT_MIN, FONT_MAX)),
    lineHeight: pick(rec.lineHeight, ["compact", "normal", "relaxed"] as const, base.lineHeight),
    visibleLines: pick(rec.visibleLines, VISIBLE_LINES_OPTIONS, base.visibleLines),
    align: pick(rec.align, ["left", "center"] as const, base.align),
    pauseOnHover: typeof rec.pauseOnHover === "boolean" ? rec.pauseOnHover : base.pauseOnHover,
    countdownSec: pick(rec.countdownSec, COUNTDOWN_OPTIONS, base.countdownSec),
    loop: typeof rec.loop === "boolean" ? rec.loop : base.loop,
    showGuide: typeof rec.showGuide === "boolean" ? rec.showGuide : base.showGuide,
    showProgress: typeof rec.showProgress === "boolean" ? rec.showProgress : base.showProgress,
    mirror: typeof rec.mirror === "boolean" ? rec.mirror : base.mirror,
    showInBar: typeof rec.showInBar === "boolean" ? rec.showInBar : base.showInBar,
    barStyle: pick(rec.barStyle, ["percent", "icon", "title"] as const, base.barStyle),
  };
}

export function normalizeScript(raw: unknown, index: number, now = Date.now()): PrompterScript | null {
  if (!isRecord(raw)) return null;
  const title = cleanTitle(raw.title);
  const body = cleanBody(raw.body);
  if (!title && !body.trim()) return null;
  const id = typeof raw.id === "string" && raw.id.trim() ? raw.id.trim() : `script-${index + 1}`;
  const updatedAt = typeof raw.updatedAt === "number" && Number.isFinite(raw.updatedAt) ? raw.updatedAt : now;
  return {
    id,
    title: title || `Script ${index + 1}`,
    body,
    updatedAt,
  };
}

export function normalizeStored(raw: unknown, now = Date.now()): StoredTeleprompter {
  const rec = isRecord(raw) ? raw : {};
  const list = Array.isArray(rec.scripts) ? rec.scripts : [];
  const seen = new Set<string>();
  const scripts: PrompterScript[] = [];
  for (let i = 0; i < list.length && scripts.length < MAX_SCRIPTS; i++) {
    const entry = normalizeScript(list[i], i, now);
    if (!entry || seen.has(entry.id)) continue;
    seen.add(entry.id);
    scripts.push(entry);
  }
  const activeRaw = typeof rec.activeId === "string" ? rec.activeId : null;
  const activeId = activeRaw && scripts.some((item) => item.id === activeRaw) ? activeRaw : scripts[0]?.id ?? null;
  const settings = normalizeSettings(rec.settings ?? rec);
  return {
    scripts,
    activeId,
    settings,
    ...(rec.sample === true ? { sample: true } : {}),
  };
}

export function moveScript(scripts: readonly PrompterScript[], id: string, toIndex: number): PrompterScript[] {
  const from = scripts.findIndex((item) => item.id === id);
  if (from < 0 || !Number.isFinite(toIndex)) return [...scripts];
  const target = clamp(Math.round(toIndex), 0, scripts.length - 1);
  if (from === target) return [...scripts];
  const next = [...scripts];
  const [moved] = next.splice(from, 1);
  next.splice(target, 0, moved);
  return next;
}

export function activeScriptOf(scripts: readonly PrompterScript[], activeId: string | null): PrompterScript | null {
  if (scripts.length === 0) return null;
  return scripts.find((item) => item.id === activeId) ?? scripts[0] ?? null;
}

export function viewportHeightPx(settings: Pick<PrompterSettings, "fontSize" | "lineHeight" | "visibleLines">): number {
  const ratio = LINE_HEIGHT_RATIOS[settings.lineHeight] ?? LINE_HEIGHT_RATIOS.normal;
  return Math.round(settings.fontSize * ratio * settings.visibleLines) + 20;
}

export function splitScriptLines(body: string): string[] {
  const normalized = cleanBody(body).trim();
  if (!normalized) return [];
  return normalized.split("\n");
}

const TYPICAL_STAGE_PX = { width: 480, height: 230 } as const;
const WIDE_CHAR = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\u3000-\u303f\uff01-\uff60]/gu;
const CJK_CHAR = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/gu;

export function countScriptUnits(body: string): number {
  const normalized = cleanBody(body).trim();
  if (!normalized) return 0;
  const cjk = normalized.match(CJK_CHAR)?.length ?? 0;
  const latin = normalized
    .replace(CJK_CHAR, " ")
    .match(/[A-Za-z0-9]+(?:['’-][A-Za-z0-9]+)*/g)?.length ?? 0;
  return cjk + latin;
}

export function scrollDurationSec(distancePx: number, speedPxPerSec: number): number {
  if (!(distancePx > 0)) return 0;
  return Math.max(1, Math.round(distancePx / clamp(speedPxPerSec, SPEED_MIN, SPEED_MAX)));
}

export function stagePaddingPx(viewportPx: number): { top: number; bottom: number } {
  return { top: Math.round(viewportPx * 0.28), bottom: Math.round(viewportPx * 0.56) };
}

export function estimateScrollPx(body: string, settings: Pick<PrompterSettings, "fontSize" | "lineHeight" | "visibleLines">): number {
  const lines = splitScriptLines(body);
  if (lines.length === 0) return 0;
  const rowPx = settings.fontSize * LINE_HEIGHT_RATIOS[settings.lineHeight];
  const textPx = lines.reduce((total, line) => {
    if (line.trim() === "") return total + settings.fontSize * 0.55;
    const wide = line.match(WIDE_CHAR)?.length ?? 0;
    const widthPx = (wide + (line.length - wide) * 0.5) * settings.fontSize;
    return total + Math.ceil(widthPx / TYPICAL_STAGE_PX.width) * rowPx;
  }, (lines.length - 1) * settings.fontSize * 0.35);
  const viewportPx = viewportHeightPx(settings);
  const padding = stagePaddingPx(viewportPx);
  return Math.max(0, Math.round(padding.top + textPx + padding.bottom - Math.max(viewportPx, TYPICAL_STAGE_PX.height)));
}

export function estimateDurationSec(body: string, settings: Pick<PrompterSettings, "speed" | "fontSize" | "lineHeight" | "visibleLines">): number {
  return scrollDurationSec(estimateScrollPx(body, settings), settings.speed);
}

export function fitsWithoutScrolling(body: string, scrollSeconds: number): boolean {
  return body.trim() !== "" && scrollSeconds === 0;
}

export function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.round(seconds));
  const mins = Math.floor(total / 60);
  const secs = total % 60;
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

export function formatPercent(progress: number): string {
  return `${Math.round(clampProgress(progress) * 100)}%`;
}

export function stepSpeed(current: number, direction: -1 | 1): number {
  return Math.round(clamp(current + direction * SPEED_STEP, SPEED_MIN, SPEED_MAX));
}

export function stepFontSize(current: number, direction: -1 | 1): number {
  return Math.round(clamp(current + direction * FONT_STEP, FONT_MIN, FONT_MAX));
}

export function advanceScroll(
  currentPx: number,
  maxPx: number,
  speedPxPerSec: number,
  deltaMs: number,
  loop: boolean,
): ScrollStepResult {
  if (maxPx <= 0) {
    return { positionPx: 0, progress: 0, reachedEnd: true };
  }
  const safeDeltaMs = clamp(deltaMs, 0, 250);
  const safeSpeed = clamp(speedPxPerSec, SPEED_MIN, SPEED_MAX);
  const nextPx = Math.max(0, currentPx) + (safeSpeed * safeDeltaMs) / 1000;
  if (nextPx >= maxPx) {
    if (loop) {
      const wrapped = nextPx % maxPx;
      return { positionPx: wrapped, progress: clamp(wrapped / maxPx, 0, 1), reachedEnd: false };
    }
    return { positionPx: maxPx, progress: 1, reachedEnd: true };
  }
  return {
    positionPx: nextPx,
    progress: clamp(nextPx / maxPx, 0, 1),
    reachedEnd: false,
  };
}

export function sampleScripts(zh: boolean, now = Date.now()): PrompterScript[] {
  if (zh) {
    return [
      {
        id: "sample-intro",
        title: "产品演示开场白",
        body: [
          "大家好，欢迎来到今天的线上分享。",
          "在接下来的十分钟里，我会带大家快速体验这个季度的新变化。",
          "",
          "首先看第一个亮点：所有高频操作都收进了屏幕顶部的悬浮岛，视线几乎不用离开镜头。",
          "录屏或者开视频会时，只需要在设置里写好讲稿，点一下播放，文字就会沿着镜头下方平稳滚动。",
          "",
          "如果中途想即兴补充两句，把鼠标移到提词区就会自动暂停；移开后无缝继续。",
          "你也可以随时用滚轮微调位置，或者用下方按钮调整语速和字号。",
          "",
          "好的，接下来我们正式进入演示环节，谢谢大家！",
        ].join("\n"),
        updatedAt: now,
      },
      {
        id: "sample-standup",
        title: "周会同步提纲",
        body: [
          "本周重点推进了三件事：",
          "第一，完成了核心页面的性能排查，帧率稳定在预期范围内。",
          "第二，整理了用户反馈最多的交互细节，已经合入主干等待测试版验证。",
          "第三，下周计划聚焦在跨平台真机验收和文档收尾。",
          "",
          "目前没有阻塞项，各位如果有需要配合的地方随时叫我。",
        ].join("\n"),
        updatedAt: now - 1000,
      },
    ];
  }
  return [
    {
      id: "sample-intro",
      title: "Product demo intro",
      body: [
        "Hi everyone, thanks for joining today's walkthrough.",
        "Over the next few minutes, I'll show you the highlights we shipped this sprint.",
        "",
        "First, everything lives right below the notch, so your eyes stay close to the camera while you speak.",
        "Just write your talking points in settings, press play, and the lines glide smoothly at your own pace.",
        "",
        "Need to improvise for a moment? Hover over the script to pause automatically, and move away to resume.",
        "You can also scroll freely with your wheel or adjust speed and font size right below.",
        "",
        "Let's dive into the live demo — thank you!",
      ].join("\n"),
      updatedAt: now,
    },
    {
      id: "sample-standup",
      title: "Weekly update outline",
      body: [
        "Three quick updates from this week:",
        "First, we wrapped up the layout pass and verified smooth rendering across dark and light themes.",
        "Second, we addressed the top feedback items and merged them ahead of the beta cut.",
        "Third, next week's focus is cross-platform verification and final polish.",
        "",
        "No blockers on my side — happy to take any questions.",
      ].join("\n"),
      updatedAt: now - 1000,
    },
  ];
}
