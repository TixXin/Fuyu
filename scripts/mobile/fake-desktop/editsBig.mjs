const MINUTE = 60_000;
const text = (value) => ({ kind: "text", text: value });
const use = (callId, name, input, edit) => ({ kind: "toolUse", callId, name, input: JSON.stringify(input), ...(edit ? { edit } : {}) });
const result = (callId, name, output) => ({ kind: "toolResult", callId, name, output, isError: false, truncated: false });

export const HIDDEN_ZERO_WIDTH = "/Users/demo/fuyu/src/zero\u200bwidth.rs";
export const HIDDEN_BIDI = "/Users/demo/fuyu/src/evil\u202etxt.rs";

const DEEP = "deep/".repeat(210);
export const LONG_SAFE = `/Users/demo/fuyu/${DEEP}safe.ts`;
export const LONG_EVIL = `/Users/demo/fuyu/${DEEP}evil.sh`;

const body = (seed) => Array.from({ length: 400 }, (_, index) => `l${index}${index === seed ? "!" : ""}`).join("\n");
const wideLine = () => `const wide = "${"0123456789".repeat(190)}";`;

export function editsBigSession(now) {
  return {
    key: "claudeCode:s-edits-big",
    provider: "claudeCode",
    sessionId: "s-edits-big",
    title: "编辑页压力：50 次大段编辑与超长路径",
    cwd: "/Users/demo/fuyu",
    phase: "idle",
    light: "done",
    updatedAt: now - 2 * MINUTE,
    remoteHost: null,
    listed: true,
    unseen: false,
    lastReply: "最后只改了一个文件。",
  };
}

export function editsBigTranscript(now) {
  const rows = [["user", [text("把大文件改 55 遍，再改两个超长路径的文件")]]];
  for (let i = 0; i < 55; i += 1) {
    const id = `b${i}`;
    rows.push(["assistant", [use(id, "Edit", { file_path: "/Users/demo/fuyu/src/big.rs" }, { path: "src/big.rs", oldText: body(i), newText: body(i + 1) })]]);
    rows.push(["user", [result(id, "Edit", "applied")]]);
  }
  rows.push(["assistant", [use("w1", "Edit", { file_path: "/Users/demo/fuyu/src/wide.rs" }, { path: "src/wide.rs", oldText: "const wide = 0;", newText: wideLine() })]]);
  rows.push(["user", [result("w1", "Edit", "applied")]]);
  rows.push(["assistant", [use("p1", "Edit", { file_path: LONG_SAFE }, { path: LONG_SAFE, oldText: "a", newText: "b" }), use("p2", "Edit", { file_path: LONG_EVIL }, { path: LONG_EVIL, oldText: "a", newText: "b" })]]);
  rows.push(["user", [result("p1", "Edit", "applied"), result("p2", "Edit", "applied")]]);
  rows.push(["assistant", [use("h1", "Edit", { file_path: HIDDEN_ZERO_WIDTH }, { path: HIDDEN_ZERO_WIDTH, oldText: "a", newText: "b" }), use("h2", "Edit", { file_path: HIDDEN_BIDI }, { path: HIDDEN_BIDI, oldText: "a", newText: "b" })]]);
  rows.push(["user", [result("h1", "Edit", "applied"), result("h2", "Edit", "applied")]]);
  rows.push(["assistant", [text("大文件、两个超长路径和两个带不可见字符的文件都改完了。")]]);
  rows.push(["user", [text("最后再改一个文件")]]);
  rows.push(["assistant", [use("z1", "Edit", { file_path: "/Users/demo/fuyu/src/last.rs" }, { path: "src/last.rs", oldText: "x", newText: "y" })]]);
  rows.push(["user", [result("z1", "Edit", "applied")]]);
  rows.push(["assistant", [text("最后只改了一个文件。")]]);
  return rows.map(([role, blocks], index) => ({ id: `y-${index + 1}`, seq: index + 1, role, blocks, model: role === "assistant" ? "claude-sonnet-5-5" : undefined, timestamp: now - (rows.length - index) * 20_000 }));
}
