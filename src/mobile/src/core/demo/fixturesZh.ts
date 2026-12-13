import { localDay, type DemoFixtures, type DemoMessage } from "./types.ts";

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

const LONG_COMMAND = [
  "set -e",
  "cd /workspace/aurora-notes",
  "git status --short",
  "pnpm install --frozen-lockfile",
  "pnpm lint",
  "pnpm test:unit",
  "pnpm build:web",
  "echo '检查静态资源清单'",
  "ls -la dist/assets",
  "tar -czf release-preview.tar.gz dist/",
  "rm -rf /workspace/aurora-notes/.cache && echo '准备上传到预发环境'",
].join("\n");

const RICH_MARKDOWN = [
  "## 排查结论",
  "`layoutHeight` 之前取的是**主屏**高度，拖到竖屏副屏时会把底栏挤出视野。",
  "",
  "1. 改为按当前屏幕的工作区高度计算",
  "2. 补了窄窗口与竖屏切换的单测",
  "",
  "```ts",
  "export function clampPanelHeight(screenHeight: number, requested: number): number {",
  "  const safeMax = Math.max(240, Math.floor(screenHeight * 0.82)); // 留出顶部状态栏与底部边距，避免窄屏越界",
  "  return Math.min(safeMax, Math.max(180, requested));",
  "}",
  "```",
  "",
  "| 屏幕场景 | 修复前 | 修复后 |",
  "|---|---|---|",
  "| 笔记本主屏 | 正常 | 正常 |",
  "| 外接横屏 | 偏高 24px | 贴合工作区 |",
  "| 竖屏副屏 | 底部按钮被截断 | 完整显示并可滚动 |",
  "",
  "> 提示：当前处于演示模式，你可以往上翻看更早消息，也可以点上方测试卡片的「看完整输出」。",
].join("\n");

const EDIT_PATCH = [
  "--- a/src/layout/panel.ts",
  "+++ b/src/layout/panel.ts",
  "@@ -18,4 +18,5 @@",
  " export function clampPanelHeight(screenHeight: number, requested: number) {",
  "-  return Math.min(screenHeight, requested);",
  "+  const safeMax = Math.max(240, Math.floor(screenHeight * 0.82));",
  "+  return Math.min(safeMax, Math.max(180, requested));",
  " }",
].join("\n");

function earlierMessages(now: number, count: number): DemoMessage[] {
  return Array.from({ length: count }, (_, index) => {
    const seq = index + 1;
    const isUser = index % 2 === 0;
    const step = Math.floor(index / 2) + 1;
    return {
      id: `demo-zh-old-${seq}`,
      seq,
      role: isUser ? "user" : "assistant",
      blocks: [
        {
          kind: "text",
          text: isUser
            ? `更早记录 #${step}：检查第 ${step} 组界面布局边界。`
            : `已完成第 ${step} 组布局核对，内边距与断行表现正常。`,
        },
      ],
      model: isUser ? undefined : "claude-sonnet",
      timestamp: now - (count - index + 20) * MINUTE,
    };
  });
}

function richTranscript(now: number, withEarlier: boolean): DemoMessage[] {
  const prefix = withEarlier ? earlierMessages(now, 84) : [];
  const baseSeq = prefix.length;
  const shortLog = Array.from({ length: 18 }, (_, i) => `PASS layout/panel.spec.ts :: case ${i + 1} (12 ms)`).join("\n");
  const recent: Omit<DemoMessage, "id" | "seq" | "timestamp">[] = [
    { role: "user", blocks: [{ kind: "text", text: "竖屏副屏打开侧边栏时底部按钮会被裁掉，帮我修一下并跑测试。" }] },
    {
      role: "assistant",
      model: "claude-sonnet",
      blocks: [
        { kind: "thinking", summary: "先定位面板高度的计算位置，再核对窄屏和竖屏场景的边界测试。" },
        { kind: "text", text: "好的，我先读取布局计算代码。" },
        { kind: "toolUse", callId: "demo-read", name: "Read", input: JSON.stringify({ file_path: "/workspace/aurora-notes/src/layout/panel.ts" }) },
      ],
    },
    {
      role: "user",
      blocks: [{ kind: "toolResult", callId: "demo-read", name: "Read", output: "export function clampPanelHeight(screenHeight: number, requested: number) {\n  return Math.min(screenHeight, requested);\n}", isError: false, truncated: false }],
    },
    {
      role: "assistant",
      model: "claude-sonnet",
      blocks: [
        { kind: "toolUse", callId: "demo-grep", name: "Grep", input: JSON.stringify({ pattern: "clampPanelHeight", path: "src/layout" }) },
        { kind: "toolUse", callId: "demo-edit", name: "Edit", input: JSON.stringify({ file_path: "/workspace/aurora-notes/src/layout/panel.ts" }), edit: { path: "src/layout/panel.ts", patch: EDIT_PATCH } },
      ],
    },
    {
      role: "user",
      blocks: [
        { kind: "toolResult", callId: "demo-grep", name: "Grep", output: "src/layout/panel.ts:18: clampPanelHeight\nsrc/layout/sidebar.ts:44: clampPanelHeight", isError: false, truncated: false },
        { kind: "toolResult", callId: "demo-edit", name: "Edit", output: "已更新 src/layout/panel.ts", isError: false, truncated: false, added: 2, removed: 1 },
      ],
    },
    {
      role: "assistant",
      model: "claude-sonnet",
      blocks: [
        { kind: "toolUse", callId: "demo-write", name: "Write", input: JSON.stringify({ file_path: "/workspace/aurora-notes/tests/panel.spec.ts" }), edit: { path: "tests/panel.spec.ts", oldText: "", newText: "test('clamps portrait screen', () => {\n  expect(clampPanelHeight(900, 880)).toBe(738);\n});" } },
        { kind: "toolUse", callId: "demo-test-run", name: "Bash", input: JSON.stringify({ command: "pnpm test:unit layout/panel.spec.ts" }) },
      ],
    },
    {
      role: "user",
      blocks: [
        { kind: "toolResult", callId: "demo-write", name: "Write", output: "已创建 tests/panel.spec.ts", isError: false, truncated: false, added: 3, removed: 0 },
        { kind: "toolResult", callId: "demo-test-run", name: "Bash", output: shortLog, isError: false, truncated: true, exitCode: 0, durationMs: 14_200 },
      ],
    },
    { role: "assistant", model: "claude-sonnet", blocks: [{ kind: "text", text: RICH_MARKDOWN }] },
  ];
  return [
    ...prefix,
    ...recent.map((row, index) => ({
      ...row,
      id: `demo-zh-r-${baseSeq + index + 1}`,
      seq: baseSeq + index + 1,
      timestamp: now - (recent.length - index) * 25_000,
    })),
  ];
}

export function buildZhFixtures(now: number, clipBytes: number): DemoFixtures {
  const fullOutput = Array.from({ length: 120 }, (_, i) => `${String(i + 1).padStart(3, "0")} PASS layout/panel.spec.ts :: 屏幕边界检查 #${i + 1} (${8 + (i % 9)} ms)`).join("\n");
  return {
    desktopName: "示例电脑",
    phoneName: "演示手机",
    sessions: [
      { key: "claudeCode:demo-need", provider: "claudeCode", sessionId: "demo-need", title: "修复竖屏副屏侧栏截断", cwd: "/workspace/aurora-notes", phase: "waiting", light: "needs", updatedAt: now - 1 * MINUTE, remoteHost: null, listed: true, unseen: false, pendingApprovals: 2, lastReply: "有两条操作等你批准，批完我会继续收尾。" },
      { key: "codex:demo-ask", provider: "codex", sessionId: "demo-ask", title: "整理秋季版本更新日志", cwd: "/workspace/lantern-docs", phase: "waiting", light: "yourTurn", updatedAt: now - 5 * MINUTE, remoteHost: null, listed: true, unseen: false, pendingApprovals: 1, lastReply: "目录结构有两个方案，需要你选一个。" },
      { key: "cursor:demo-run", provider: "cursor", sessionId: "demo-run", title: "重构搜索框与快捷键提示", cwd: "/workspace/pocket-studio", phase: "working", light: "working", updatedAt: now - 15_000, remoteHost: null, listed: true, unseen: false, turnStartedAt: now - 4 * MINUTE, lastReply: "正在运行组件测试并核对键盘焦点…" },
      { key: "opencode:demo-done", provider: "opencode", sessionId: "demo-done", title: "导出 Markdown 表格样式优化", cwd: "/workspace/lantern-docs", phase: "idle", light: "done", updatedAt: now - 48 * MINUTE, remoteHost: null, listed: true, unseen: false, lastReply: "全部 36 项单测已通过，改动已整理完毕。" },
      { key: "gemini:demo-fail", provider: "gemini", sessionId: "demo-fail", title: "更新离线词典索引", cwd: "/workspace/compass-cli", phase: "failed", light: "failed", updatedAt: now - 22 * MINUTE, remoteHost: null, listed: true, unseen: false, lastReply: "构建失败：输入索引文件缺少版本号字段。" },
    ],
    approvals: [
      {
        id: 1,
        kind: "permission",
        agent: "claudeCode",
        sessionId: "demo-need",
        cwd: "/workspace/aurora-notes",
        toolName: "Bash",
        toolInput: { command: LONG_COMMAND, description: "执行构建并清理缓存" },
        receivedAt: now - 45_000,
        canDecide: true,
      },
      {
        id: 2,
        kind: "permission",
        agent: "claudeCode",
        sessionId: "demo-need",
        cwd: "/workspace/aurora-notes",
        toolName: "Edit",
        toolInput: {
          file_path: "/workspace/aurora-notes/src/layout/panel.ts",
          old_string: "export function clampPanelHeight(screenHeight: number, requested: number) {\n  return Math.min(screenHeight, requested);\n}",
          new_string: "export function clampPanelHeight(screenHeight: number, requested: number) {\n  const safeMax = Math.max(240, Math.floor(screenHeight * 0.82));\n  return Math.min(safeMax, Math.max(180, requested));\n}",
        },
        receivedAt: now - 20_000,
        canDecide: true,
        sessionAllow: {
          id: "demo-allow-edit-panel",
          kind: "path",
          summary: { "zh-CN": "本会话允许编辑 aurora-notes/src/layout/ 下的文件", en: "Allow editing files in aurora-notes/src/layout/ for this session" },
          rule: "Edit(src/layout/**)",
        },
      },
      {
        id: 3,
        kind: "question",
        agent: "codex",
        sessionId: "demo-ask",
        cwd: "/workspace/lantern-docs",
        toolName: "AskUserQuestion",
        toolInput: {
          questions: [
            {
              question: "更新日志要按「功能分类」排，还是按「发布日期」倒序排？",
              options: [{ label: "按功能分类" }, { label: "按发布日期倒序" }],
            },
          ],
        },
        receivedAt: now - 3 * MINUTE,
        canDecide: false,
      },
    ],
    transcripts: {
      "demo-need": richTranscript(now, true),
      "demo-run": richTranscript(now, false),
      "demo-ask": [
        { id: "demo-zh-a1", seq: 1, role: "user", blocks: [{ kind: "text", text: "帮我把最近两周的改动整理成一份简洁的版本说明。" }], timestamp: now - 7 * MINUTE },
        { id: "demo-zh-a2", seq: 2, role: "assistant", model: "codex-preview", blocks: [{ kind: "text", text: "草稿已经归类好了，你更希望按哪种方式排版？\n\n- **A. 按功能分类**：新功能、体验优化、问题修复\n- **B. 按发布日期倒序**：方便对照每次提交" }], timestamp: now - 5 * MINUTE },
      ],
      "demo-done": [
        { id: "demo-zh-d1", seq: 1, role: "user", blocks: [{ kind: "text", text: "导出的 Markdown 表格在窄屏下容易换行错位，帮忙优化一下。" }], timestamp: now - 52 * MINUTE },
        { id: "demo-zh-d2", seq: 2, role: "assistant", model: "opencode-fast", blocks: [{ kind: "text", text: "已调整表格列宽计算和横向滚动容器，全部 36 项单测通过。" }], timestamp: now - 48 * MINUTE },
      ],
      "demo-fail": [
        { id: "demo-zh-f1", seq: 1, role: "user", blocks: [{ kind: "text", text: "帮我重新生成本地词典索引。" }], timestamp: now - 25 * MINUTE },
        { id: "demo-zh-f2", seq: 2, role: "assistant", model: "gemini-pro", blocks: [{ kind: "error", message: "索引生成失败：schemaVersion 字段缺失，请先补充源文件头部信息后重试。" }], timestamp: now - 22 * MINUTE },
      ],
    },
    fullToolOutput: fullOutput,
    todosToday: [
      { id: "demo-t1", title: "确认秋季版本更新日志排版", completed: false, createdAt: now - 2 * 60 * MINUTE, project: "Lantern", deadline: localDay(now + 2 * DAY) },
      { id: "demo-t2", title: "在演示模式里体验一次审批与待办编辑", completed: false, createdAt: now - 90 * MINUTE, project: "示例" },
      { id: "demo-t3", title: "整理下周评审要展示的界面截图", completed: false, createdAt: now - 30 * MINUTE },
      { id: "demo-t4", title: "检查窄屏字体放大后的换行效果", completed: true, createdAt: now - 180 * MINUTE, project: "Aurora" },
    ],
    todosTomorrow: [
      { id: "demo-t5", title: "复核预发环境的构建清单", completed: false, createdAt: now - 60 * MINUTE, project: "Aurora" },
    ],
    todosYesterday: [
      { id: "demo-t6", title: "清理旧版测试夹具", completed: true, createdAt: now - DAY, project: "Compass" },
    ],
    clips: [
      { id: "demo-c1", text: "https://example.com/aurora-notes/changelog", truncated: false, copiedAt: now - 2 * MINUTE, favorite: false, kind: "text" },
      { id: "demo-c2", text: "竖屏副屏打开侧边栏时按当前屏幕工作区高度 82% 封顶，避免底部操作按钮被裁切。这段示例文字稍长，用来展示列表预览与一键复制。".repeat(2), truncated: true, copiedAt: now - 6 * MINUTE, favorite: false, kind: "text" },
      { id: "demo-c3", text: "", truncated: false, copiedAt: now - 12 * MINUTE, favorite: true, kind: "image", image: { width: 160, height: 90, bytes: clipBytes } },
      { id: "demo-c4", text: "const safeMax = Math.max(240, Math.floor(screenHeight * 0.82));", truncated: false, copiedAt: now - 25 * MINUTE, favorite: false, kind: "text" },
    ],
    files: [
      { id: "demo-f1", name: "更新日志草稿.md", isDir: false, size: 420, missing: false, content: "# 秋季版本更新日志（示例）\n\n- 优化窄屏与竖屏副屏布局\n- 支持在手机上查看完整工具输出\n- 补齐多电脑离线提示\n" },
      { id: "demo-f2", name: "界面布局草图.png", isDir: false, size: clipBytes, missing: false },
      { id: "demo-f3", name: "设计素材", isDir: true, size: 0, missing: false },
      { id: "demo-f4", name: "旧版归档.zip", isDir: false, size: 1_048_576, missing: true },
    ],
    tracks: [
      { title: "晴日微风", artist: "海边录音室", sourceApp: "音乐" },
      { title: "夜间代码雨", artist: "合成器手记", sourceApp: "音乐" },
      { title: "午后咖啡馆", artist: "轻声乐队", sourceApp: "音乐" },
    ],
    actions: [
      { id: "demo-a1", title: { "zh-CN": "专注免打扰", en: "Focus mode" }, risk: "low", output: "已切换为专注免打扰（示例）" },
      { id: "demo-a2", title: { "zh-CN": "清理临时构建缓存", en: "Clean build cache" }, risk: "high", output: "需要在电脑上确认" },
    ],
    windows: [
      { windowId: 101, app: "计算器", title: "计算器", focused: true, minimized: false, restricted: false, width: 320, height: 200 },
      { windowId: 102, app: "终端", title: "aurora-notes — shell", focused: false, minimized: false, restricted: false, width: 900, height: 600 },
      { windowId: 103, app: "浏览器", title: "示例文档中心", focused: false, minimized: true, restricted: false, width: 1200, height: 800 },
      { windowId: 104, app: "密码保险箱", title: "密码保险箱", focused: false, minimized: false, restricted: true, width: 720, height: 540 },
    ],
    windowNodes: [
      { ref: "n1", role: "text field", name: "显示结果", value: "42", box: { x: 0.05, y: 0.2, w: 0.9, h: 0.18 }, actions: ["focus", "setValue"], enabled: true },
      { ref: "n2", role: "button", name: "7", box: { x: 0.06, y: 0.46, w: 0.2, h: 0.18 }, actions: ["press"], enabled: true },
      { ref: "n3", role: "button", name: "8", box: { x: 0.28, y: 0.46, w: 0.2, h: 0.18 }, actions: ["press"], enabled: true },
      { ref: "n4", role: "button", name: "等号", box: { x: 0.72, y: 0.46, w: 0.2, h: 0.18 }, actions: ["press"], enabled: true },
    ],
    weatherTitle: "晴湾市",
    weatherItems: [
      { id: "w-now", title: "21° 多云转晴", caption: "微风，适合出门散步" },
      { id: "w-next", title: "明天 18° 晴", caption: "空气清新", action: { method: "refresh", label: "刷新" } },
    ],
    auditDevices: ["示例手机", "平板示例"],
    replyChunks: (prompt) => {
      const topic = prompt.trim().slice(0, 24) || "这条消息";
      return [
        `收到「${topic}」。`,
        "这是演示模式下的逐字回复效果，",
        "用来预览流式输出与随时停止。",
        "\n\n",
        "1. 你可以点击底部红色按钮体验**立即停止**\n",
        "2. 也可以切到「审批」页批准或拒绝示例操作\n",
        "3. 连上你的电脑后，这里会实时同步真实的 AI 会话。",
      ];
    },
    approvalNote: (decision, toolName, message) => {
      const action = decision === "deny" ? "已拒绝" : decision === "allowSession" ? "已本会话允许" : "已批准";
      return `${action} ${toolName}${message ? `（附言：${message}）` : ""}`;
    },
    afterApprovalsReply: "示例审批已全部处理完毕，会话状态已更新为已完成。",
    stopNote: "已按你的要求停止本轮演示回复。",
  };
}
