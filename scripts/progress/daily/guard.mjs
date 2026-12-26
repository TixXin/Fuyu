import os from "node:os";

const WORDS = ["安全", "漏洞", "绕过", "令牌", "密钥", "token"];
const PATTERNS = [
  ["本机路径", /[a-z]:[\\/]|\/(?:users|home|private|var)\/|appdata/i],
  ["邮箱", /[\w.+-]+@[\w-]+\.\w+/],
];

export function machineWords() {
  return [os.userInfo().username, os.hostname()].filter((word) => word.length >= 3);
}

export function visibleText(html) {
  return html.replace(/<(style|script)\b[\s\S]*?<\/\1>/g, " ").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ");
}

export function findPrivate(text, machine = machineWords()) {
  const lower = text.toLowerCase();
  return [
    ...WORDS.filter((word) => lower.includes(word)),
    ...PATTERNS.filter(([, pattern]) => pattern.test(text)).map(([name]) => name),
    ...(machine.some((word) => lower.includes(word.toLowerCase())) ? ["用户名或机器名"] : []),
  ];
}
