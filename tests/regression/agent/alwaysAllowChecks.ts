const SWITCH_MODE = { type: "setMode", mode: "bypassPermissions", destination: "session" };
const RULES = ["Bash(git status *)", "Bash(git push *)", "Read(//tmp/**)"];
const MANY = [
  SWITCH_MODE,
  { type: "addRules", rules: [{ toolName: "Bash", ruleContent: "git status *" }, { toolName: "Bash", ruleContent: "git push *" }], behavior: "allow", destination: "localSettings" },
  { type: "addRules", rules: [{ toolName: "Read", ruleContent: "//tmp/**" }], behavior: "allow", destination: "session" },
];

export async function checkAlwaysAllow(page: {
  send: (name: string, suggestions: unknown[]) => Promise<unknown>;
  current: () => string | null;
  decided: () => string | undefined;
  button: (label: string) => HTMLButtonElement | undefined;
  click: (target: HTMLElement | undefined) => Promise<unknown>;
  until: (ready: () => boolean) => Promise<unknown>;
  check: (passed: boolean, label: string) => void;
}) {
  const press = async (label: string, decision: string) => {
    await page.until(() => page.button(label)?.disabled === false);
    await page.click(page.button(label));
    await page.until(() => page.decided() === decision && page.current() === null);
  };
  await page.send("a1", MANY);
  await page.until(() => page.current() === "a1" && Boolean(page.button("始终允许 3 条")));
  page.check(RULES.every((rule) => Boolean(page.button("始终允许 3 条")?.title.includes(rule))), "建议里有多条规则时，按钮写出条数，提示里逐条列全");
  await press("始终允许 3 条", "a1:allowAlways");
  await page.send("a2", [SWITCH_MODE]);
  await page.until(() => page.current() === "a2");
  page.check(!page.button("始终允许"), "建议里只有切换权限模式时不显示「始终允许」");
  await press("允许", "a2:allow");
}
