const MINUTE = 60_000;
const text = (value) => ({ kind: "text", text: value });
const use = (callId, name, input, edit) => ({ kind: "toolUse", callId, name, input: JSON.stringify(input), ...(edit ? { edit } : {}) });
const result = (callId, name, output, extra = {}) => ({ kind: "toolResult", callId, name, output, isError: false, truncated: false, ...extra });

const MARK = "\n...[truncated]";

function longBody() {
  let out = "";
  for (let i = 0; out.length < 2048; i += 1) out += `    let step_${i} = monitor.scale_factor() * ${i}.0; // 每个屏单独算一次缩放\n`;
  return `${out.slice(0, 2048)}${MARK}`;
}

const PATCH = [
  "*** Begin Patch",
  "*** Update File: src/window/bounds.rs",
  "@@",
  " pub fn clamp(rect: Rect) -> Rect {",
  "-    rect",
  "+    rect.clamp_to(monitor_of(rect))",
  " }",
  "*** Add File: src/window/scale_tests.rs",
  "+#[test]",
  "+fn clamps_on_side_monitor() {",
  "+    assert!(true);",
  "+}",
  "*** End Patch",
].join("\n");

export function editsSession(now) {
  return {
    key: "claudeCode:s-edits",
    provider: "claudeCode",
    sessionId: "s-edits",
    title: "副屏缩放：多个文件的编辑",
    cwd: "/Users/demo/fuyu",
    phase: "idle",
    light: "done",
    updatedAt: now - MINUTE,
    remoteHost: null,
    listed: true,
    unseen: false,
    lastReply: "改完了，三个文件。",
  };
}

export function editsTranscript(now) {
  const rows = [
    ["user", [text("先把配置里的缩放默认值改成 1.0")]],
    ["assistant", [use("e0", "Edit", { file_path: "/Users/demo/fuyu/config/app.toml" }, { path: "config/app.toml", oldText: "scale = 0.0", newText: "scale = 1.0" })]],
    ["user", [result("e0", "Edit", "applied")]],
    ["assistant", [text("配置改好了。")]],
    ["user", [text("再修副屏缩放，补上测试")]],
    ["assistant", [use("e1", "Edit", { file_path: "/Users/demo/fuyu/src/window/resize.rs" }, { path: "src/window/resize.rs", oldText: "let origin = monitor.position();", newText: "let scale = monitor.scale_factor();\nlet origin = monitor.position().to_logical::<f64>(scale);" })]],
    ["user", [result("e1", "Edit", "applied")]],
    ["assistant", [use("e2", "Edit", { file_path: "/Users/demo/fuyu/src/window/resize.rs" }, { path: "src/window/resize.rs", oldText: "    let step = 1.0;", newText: longBody() })]],
    ["user", [result("e2", "Edit", "applied")]],
    ["assistant", [use("e3", "apply_patch", { input: PATCH }, { path: "src/window/bounds.rs", patch: PATCH })]],
    ["user", [result("e3", "apply_patch", "applied")]],
    ["assistant", [use("e4", "Edit", { file_path: "/Users/demo/fuyu/src/window/failed.rs" }, { path: "src/window/failed.rs", oldText: "a", newText: "b" })]],
    ["user", [result("e4", "Edit", "old string not found", { isError: true })]],
    ["assistant", [text("改完了，三个文件。")]],
  ];
  return rows.map(([role, blocks], index) => ({ id: `x-${index + 1}`, seq: index + 1, role, blocks, model: role === "assistant" ? "claude-sonnet-5-5" : undefined, timestamp: now - (rows.length - index) * 30_000 }));
}
