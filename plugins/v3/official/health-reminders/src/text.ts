import { currentLocale } from "./locale.ts";
import type { BarMetric, PauseReason, ReminderKind } from "./model.ts";

const zh = () => currentLocale() === "zh-CN";

export const PAGE_TITLE = {
  "zh-CN": "健康提醒",
  en: "Health Reminders",
} as const;

export const COMMAND_TITLES = {
  drink: { "zh-CN": "记录喝水 +1 杯", en: "Log +1 cup of water" },
  stand: { "zh-CN": "标记已起身", en: "Mark stood up" },
  eyeRestDone: { "zh-CN": "护眼休息完成", en: "Finish eye rest" },
  togglePause: { "zh-CN": "暂停 / 继续健康提醒", en: "Pause or resume health reminders" },
} as const;

export const NOTICE_ACTIONS = {
  stand: ["已起身", "Stood up"],
  drink: ["+1 杯", "+1 cup"],
  eyeRestDone: ["休息完成", "Done resting"],
  snooze: [
    ["sedentary", /^(?:稍后 \d+ 分钟|Snooze \d+m)$/],
    ["water", /^(?:\d+ 分钟后再喝|Drink in \d+m)$/],
    ["eyeCare", /^(?:推迟 \d+ 分钟|Delay \d+m)$/],
  ],
} as const;

export function snoozedKind(action: string): ReminderKind | null {
  return NOTICE_ACTIONS.snooze.find(([, label]) => label.test(action))?.[0] ?? null;
}

export const text = {
  get title() {
    return zh() ? "健康提醒" : "Health Reminders";
  },
  get pauseAll() {
    return zh() ? "暂停提醒" : "Pause";
  },
  get resumeAll() {
    return zh() ? "继续提醒" : "Resume";
  },
  get openSettings() {
    return zh() ? "设置" : "Settings";
  },
  get allDisabled() {
    return zh() ? "久坐、喝水与护眼提醒均已关闭，可在设置中按需开启。" : "All reminders are off. Turn on any of them in Settings.";
  },
  pauseBadge(reason: Exclude<PauseReason, null>) {
    if (reason === "manual") return zh() ? "已暂停" : "Paused";
    if (reason === "quiet") return zh() ? "全屏 / 勿扰暂停" : "Paused (Quiet)";
    if (reason === "locked") return zh() ? "锁屏已重置" : "Locked · Reset";
    return zh() ? "离开已重置" : "Away · Reset";
  },
  kindName(kind: ReminderKind) {
    if (kind === "sedentary") return zh() ? "久坐提醒" : "Stand Up";
    if (kind === "water") return zh() ? "喝水提醒" : "Hydration";
    return zh() ? "护眼休息" : "Eye Care";
  },
  dueTitle(kind: ReminderKind) {
    if (kind === "sedentary") return zh() ? "该起身活动了" : "Time to stand up";
    if (kind === "water") return zh() ? "该喝杯水了" : "Time for water";
    return zh() ? "休息时间到" : "Time to rest your eyes";
  },
  dueBody(kind: ReminderKind, opts: { intervalMinutes?: number; cups?: number; goal?: number; restSeconds?: number }) {
    if (kind === "sedentary") {
      return zh()
        ? `已连续工作 ${opts.intervalMinutes ?? 45} 分钟，起身伸展一下。`
        : `You have been working for ${opts.intervalMinutes ?? 45}m. Stand up and stretch.`;
    }
    if (kind === "water") {
      return zh()
        ? `今日已喝 ${opts.cups ?? 0}/${opts.goal ?? 8} 杯，补充一点水分。`
        : `${opts.cups ?? 0}/${opts.goal ?? 8} cups today. Take a sip of water.`;
    }
    return zh()
      ? `远眺放松 ${opts.restSeconds ?? 20} 秒（不锁屏，可随时推迟）。`
      : `Look away for ${opts.restSeconds ?? 20}s (non-blocking, snooze anytime).`;
  },
  get stoodUp() {
    return zh() ? "已起身" : "Stood up";
  },
  get addCup() {
    return zh() ? "+1 杯" : "+1 cup";
  },
  get minusCup() {
    return zh() ? "减一杯" : "Remove one cup";
  },
  get startRest() {
    return zh() ? "开始休息" : "Start rest";
  },
  get restDone() {
    return zh() ? "休息完成" : "Done";
  },
  snooze(minutes: number) {
    return zh() ? `推迟 ${minutes}m` : `Snooze ${minutes}m`;
  },
  noticeSnooze(kind: ReminderKind, minutes: number) {
    if (kind === "eyeCare") return zh() ? `推迟 ${minutes} 分钟` : `Delay ${minutes}m`;
    if (kind === "water") return zh() ? `${minutes} 分钟后再喝` : `Drink in ${minutes}m`;
    return zh() ? `稍后 ${minutes} 分钟` : `Snooze ${minutes}m`;
  },
  noticePrimary(kind: ReminderKind) {
    if (kind === "sedentary") return zh() ? "已起身" : "Stood up";
    if (kind === "water") return zh() ? "+1 杯" : "+1 cup";
    return zh() ? "休息完成" : "Done resting";
  },
  sedentaryMeta(stands: number, idleMin: number) {
    return zh() ? `今日起身 ${stands} 次 · 空闲 ${idleMin}m 自动重置` : `${stands} stands · resets after ${idleMin}m idle`;
  },
  waterProgress(cups: number, goal: number, ml: number) {
    return zh() ? `${cups} / ${goal} 杯 (${cups * ml} ml)` : `${cups} / ${goal} cups (${cups * ml} ml)`;
  },
  get waterGoalDone() {
    return zh() ? "已达标 · 今日免打扰" : "Goal met · Quiet today";
  },
  eyeMeta(rests: number, restSec: number) {
    return zh() ? `今日护眼 ${rests} 次 · 每次 ${restSec}s` : `${rests} breaks · ${restSec}s each`;
  },
  restingStatus(countdown: string) {
    return zh() ? `远眺休息中 ${countdown}` : `Resting eyes ${countdown}`;
  },
  snoozedLabel(countdown: string) {
    return zh() ? `已推迟 · ${countdown}` : `Snoozed · ${countdown}`;
  },
  barDue(kind: ReminderKind) {
    if (kind === "sedentary") return zh() ? "起身" : "Stand";
    if (kind === "water") return zh() ? "喝水" : "Water";
    return zh() ? "护眼" : "Eyes";
  },
  minutes(n: number) {
    return zh() ? `${n} 分钟` : `${n} min`;
  },
  seconds(n: number) {
    return zh() ? `${n} 秒` : `${n} sec`;
  },
  cups(n: number) {
    return zh() ? `${n} 杯` : `${n} cups`;
  },
  settings: {
    get sedentaryGroup() {
      return zh() ? "久坐提醒" : "Stand-Up Reminder";
    },
    get waterGroup() {
      return zh() ? "喝水提醒" : "Hydration Reminder";
    },
    get eyeGroup() {
      return zh() ? "护眼提醒（不锁屏通知模式）" : "Eye Care (Non-Blocking)";
    },
    get behaviorGroup() {
      return zh() ? "勿扰与收起条" : "Quiet Mode & Collapsed Bar";
    },
    get enabled() {
      return zh() ? "开启" : "Enabled";
    },
    get workInterval() {
      return zh() ? "连续工作间隔" : "Work interval";
    },
    get idleReset() {
      return zh() ? "空闲自动重置" : "Auto-reset when idle";
    },
    get snoozeDuration() {
      return zh() ? "稍后推迟时长" : "Snooze duration";
    },
    get waterInterval() {
      return zh() ? "喝水提醒间隔" : "Reminder interval";
    },
    get dailyGoal() {
      return zh() ? "每日饮水目标" : "Daily cup goal";
    },
    get quietAfterGoal() {
      return zh() ? "达标后当日免打扰" : "Mute reminders once goal is met";
    },
    get eyeInterval() {
      return zh() ? "护眼提醒间隔" : "Screen interval";
    },
    get eyeRestSeconds() {
      return zh() ? "单次远眺倒计时" : "Rest duration";
    },
    get pauseOnQuiet() {
      return zh() ? "全屏游戏 / 勿扰时自动暂停提醒" : "Auto-pause during fullscreen games or quiet mode";
    },
    get sound() {
      return zh() ? "到点轻柔提示音" : "Gentle chime when due";
    },
    get showInBar() {
      return zh() ? "在收起条显示进度" : "Show progress in collapsed bar";
    },
    get barMetric() {
      return zh() ? "收起条显示内容" : "Collapsed bar metric";
    },
    barMetricLabel(metric: BarMetric) {
      if (metric === "water") return zh() ? "今日喝水" : "Water cups";
      if (metric === "sedentary") return zh() ? "久坐倒计时" : "Stand timer";
      return zh() ? "最近提醒" : "Next due";
    },
    get idleUnsupported() {
      return zh() ? "当前浮屿版本未提供系统空闲检测，空闲重置暂不可用。" : "System idle detection is unavailable on this Fuyu version.";
    },
  },
} as const;
