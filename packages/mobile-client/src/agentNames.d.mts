export declare const AGENT_DISPLAY_NAMES: {
  readonly codex: "Codex";
  readonly claudeCode: "Claude Code";
  readonly workbuddy: "WorkBuddy";
  readonly antigravity: "Antigravity";
  readonly dsh: "DeepSeek Harness";
  readonly opencode: "opencode";
  readonly qoder: "Qoder";
  readonly codebuddy: "CodeBuddy";
  readonly qwen: "Qwen Code";
  readonly trae: "TRAE";
  readonly traeCn: "TRAE CN";
  readonly zcode: "ZCode";
  readonly kimiCode: "Kimi Code";
  readonly mimo: "MiMo Code";
  readonly grok: "Grok CLI";
  readonly copilot: "GitHub Copilot CLI";
  readonly droid: "Droid";
  readonly pi: "pi";
  readonly cursor: "Cursor";
  readonly doubao: "Doubao";
  readonly hermes: "Hermes";
};

export declare const USAGE_DISPLAY_NAMES: {
  readonly glm: "GLM";
  readonly openrouter: "OpenRouter";
  readonly newapi: "New API";
  readonly sub2api: "Sub2API";
};

export declare const AGENT_NAME_ALIASES: Readonly<Record<string, string>>;

export declare function agentDisplayName(provider: string): string;
