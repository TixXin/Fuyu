export declare const AGENT_RULES_FILE: "AGENTS.md";
/** Where the block points by default: the docs folder of the installed fuyu-plugin. */
export declare const SDK_DOCS: "node_modules/fuyu-plugin/docs";
export declare const AGENT_RULES_BEGIN: "<!-- BEGIN:fuyu-plugin-agent-rules -->";
export declare const AGENT_RULES_END: "<!-- END:fuyu-plugin-agent-rules -->";
/** Put this anywhere in AGENTS.md and `dev` and `check` leave the file alone. */
export declare const AGENT_RULES_OFF: "<!-- fuyu-plugin-agent-rules: off -->";
/** The block `dev` and `check` keep in AGENTS.md, markers included, pointing at `docs` (default node_modules/fuyu-plugin/docs). */
export declare function agentRules(options?: { docs?: string }): string;
/** Where the project's AGENTS.md block points: the docs of the fuyu-plugin it installs, or of the Fuyu checkout it links. */
export declare function agentDocsPath(dir: string): string;
/**
 * Brings the block in the project's AGENTS.md up to date and leaves the rest of the file as it is: appends the block
 * to a file without one, and does nothing when there is no AGENTS.md, when it holds AGENT_RULES_OFF, or when its
 * markers are broken ("damaged"). With `dryRun` it writes nothing and the status says what it would do.
 */
export declare function syncAgentRules(dir: string, options?: { dryRun?: boolean }): { file: string; status: "missing" | "off" | "added" | "current" | "updated" | "damaged" };
/** `syncAgentRules` for `dev` and `check`: says through `write` what changed or why the file was left alone, and never throws. */
export declare function keepAgentRules(dir: string, write: (text: string) => void): ReturnType<typeof syncAgentRules> | { file: string; status: "failed" };
