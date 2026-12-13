import type { PinyinOf } from "../../lib/pinyin/pinyin.ts";

const SHORT_LATIN = /^[a-z]{1,3}$/;
const QUESTION_HEAD = /^(?:怎么才能|怎么样|怎么|怎样|如何|哪里可以|哪里|在哪里|在哪)/;
const QUESTION_TAIL = /(?:在哪里|在哪|怎么办|怎么弄|怎么设置|吗|呢)$/;

const ALIASES: readonly { says: readonly string[]; means: readonly string[] }[] = [
  { says: ["夜间模式", "夜间", "黑夜模式", "暗黑模式", "暗色模式", "暗色", "黑色模式", "日间模式", "白天模式"], means: ["深色", "浅色"] },
  { says: ["换肤", "皮肤", "换主题", "换颜色", "改颜色"], means: ["主题", "配色"] },
  { says: ["关闭通知", "关通知", "关掉通知", "关闭提醒", "关掉提醒", "不要提醒", "别提醒", "静音", "太吵"], means: ["勿扰", "免打扰", "通知中心", "提示音"] },
  { says: ["客服", "联系客服", "人工", "求助", "联系我们"], means: ["交流群", "反馈"] },
  { says: ["开机启动", "开机自启", "自启动", "自动启动", "开机"], means: ["登录时打开", "开机自启"] },
  { says: ["岛太大", "岛太小", "变大", "变小", "放大", "缩小"], means: ["缩放", "大小", "尺寸"] },
  { says: ["挡住", "挡视线", "碍事", "遮挡"], means: ["贴边", "鼠标穿透", "自动贴边"] },
  { says: ["换位置", "移动", "挪动", "居中"], means: ["位置"] },
  { says: ["耗电", "费电", "卡顿", "很卡", "发热"], means: ["省电", "内存监控"] },
  { says: ["升级", "新版本"], means: ["更新"] },
  { says: ["换电脑", "搬家", "迁移"], means: ["备份", "恢复", "同步"] },
  { says: ["截屏", "屏幕截图"], means: ["截图"] },
  { says: ["night mode", "night", "dark mode", "darkmode"], means: ["dark"] },
  { says: ["mute", "silence", "turn off notifications", "disable notifications"], means: ["do not disturb", "notifications"] },
  { says: ["support", "contact"], means: ["feedback", "community"] },
].map(({ says, means }) => ({ says: says.map(normalizeSearchText), means: means.map(normalizeSearchText) }));

export function normalizeSearchText(text: string) {
  return text.normalize("NFKC").toLowerCase().replace(/[\s\p{P}\p{S}]+/gu, "");
}

export function plainQuery(query: string) {
  const trimmed = query.trim();
  const plain = trimmed.replace(QUESTION_HEAD, "").replace(QUESTION_TAIL, "").trim();
  return plain === "" ? trimmed : plain;
}

export function textHasWord(text: string, word: string) {
  if (!SHORT_LATIN.test(word)) return normalizeSearchText(text).includes(word);
  const tokens = text.normalize("NFKC").toLowerCase().split(/[^a-z]+/);
  return tokens.some((token) => (word.length === 3 ? token.startsWith(word) : token === word));
}

export function aliasesOf(word: string): readonly string[] {
  return ALIASES.filter(({ says }) => says.includes(word)).flatMap(({ means }) => means);
}

const SYNONYMS: readonly (readonly string[])[] = [
  ["提醒", "通知", "弹出", "横幅", "提示"],
  ["透明", "不透明度", "透明度", "变淡"],
  ["快捷键", "按键", "热键", "组合键"],
  ["声音", "音效", "提示音", "声音包", "音量"],
  ["歌词", "逐字"],
  ["剪贴板", "复制", "粘贴"],
  ["圆角", "超椭圆"],
  ["贴边", "隐藏", "收起"],
  ["opacity", "transparent", "transparency", "dim"],
  ["reminder", "notification", "alert", "notice", "banner"],
  ["shortcut", "hotkey", "keys"],
  ["sound", "audio", "volume"],
  ["agent", "claude", "codex"],
  ["lyrics", "karaoke"],
  ["clipboard", "copy", "paste"],
].map((group) => group.map(normalizeSearchText));

const LATIN = /^[a-z]+$/;

export function wordVariants(word: string): string[] {
  const variants = new Set([word]);
  for (const group of SYNONYMS) if (group.includes(word)) group.forEach((other) => variants.add(other));
  aliasesOf(word).forEach((other) => variants.add(other));
  return [...variants];
}

const pinyinCache = new Map<string, { full: string; initials: string }>();

function pinyinFor(text: string, pinyin: PinyinOf) {
  let found = pinyinCache.get(text);
  if (!found) pinyinCache.set(text, (found = pinyin(text)));
  return found;
}

export function pinyinHasWord(text: string, word: string, pinyin: PinyinOf | null) {
  if (!pinyin || word.length < 2 || !LATIN.test(word)) return false;
  const { full, initials } = pinyinFor(text, pinyin);
  return initials.includes(word) || (word.length >= 3 && full.includes(word));
}
