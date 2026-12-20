export const AGENT_DISPLAY_NAMES = Object.freeze({
  codex: "Codex",
  claudeCode: "Claude Code",
  workbuddy: "WorkBuddy",
  antigravity: "Antigravity",
  dsh: "DeepSeek Harness",
  opencode: "opencode",
  qoder: "Qoder",
  codebuddy: "CodeBuddy",
  qwen: "Qwen Code",
  trae: "TRAE",
  traeCn: "TRAE CN",
  zcode: "ZCode",
  kimiCode: "Kimi Code",
  mimo: "MiMo Code",
  grok: "Grok CLI",
  copilot: "GitHub Copilot CLI",
  droid: "Droid",
  pi: "pi",
  cursor: "Cursor",
  doubao: "Doubao",
  hermes: "Hermes",
});

export const USAGE_DISPLAY_NAMES = Object.freeze({
  glm: "GLM",
  openrouter: "OpenRouter",
  newapi: "New API",
  sub2api: "Sub2API",
});

export const AGENT_NAME_ALIASES = Object.freeze({
  claude: AGENT_DISPLAY_NAMES.claudeCode,
  "claude-code": AGENT_DISPLAY_NAMES.claudeCode,
  agy: AGENT_DISPLAY_NAMES.antigravity,
  kimi: AGENT_DISPLAY_NAMES.kimiCode,
  "kimi-code": AGENT_DISPLAY_NAMES.kimiCode,
  gemini: "Gemini CLI",
  deepseek: "DeepSeek",
});

export function agentDisplayName(provider) {
  if (typeof provider !== "string") return "";
  if (Object.hasOwn(AGENT_DISPLAY_NAMES, provider)) return AGENT_DISPLAY_NAMES[provider];
  if (Object.hasOwn(USAGE_DISPLAY_NAMES, provider)) return USAGE_DISPLAY_NAMES[provider];
  if (Object.hasOwn(AGENT_NAME_ALIASES, provider)) return AGENT_NAME_ALIASES[provider];
  return provider;
}
