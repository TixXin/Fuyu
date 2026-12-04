export type FuyuEslintRuleName = "no-unmanaged-timer" | "no-unmanaged-listener" | "no-injected-style" | "review-sensitive";

export interface FuyuEslintRule {
  meta: {
    type: "problem" | "suggestion";
    docs: { description: string; url: string };
    schema: [];
    messages: Record<string, string>;
  };
  create(context: any): Record<string, (node: any) => void>;
}

export interface FuyuEslintConfig {
  name: string;
  files: string[];
  ignores?: string[];
  plugins?: { fuyu: FuyuEslintPlugin };
  rules: Partial<Record<`fuyu/${FuyuEslintRuleName}`, "error" | "warn">>;
}

export interface FuyuEslintPlugin {
  meta: { name: string };
  rules: Readonly<Record<FuyuEslintRuleName, FuyuEslintRule>>;
  configs: { recommended: FuyuEslintConfig[] };
}

export declare const FILES: readonly string[];
export declare const TEST_FILES: readonly string[];
export declare const rules: FuyuEslintPlugin["rules"];
export declare const configs: FuyuEslintPlugin["configs"];
declare const plugin: FuyuEslintPlugin;
export default plugin;
