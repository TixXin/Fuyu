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
  "echo 'Verify static asset manifest'",
  "ls -la dist/assets",
  "tar -czf release-preview.tar.gz dist/",
  "rm -rf /workspace/aurora-notes/.cache && echo 'Ready for staging upload'",
].join("\n");

const RICH_MARKDOWN = [
  "## Root cause",
  "`layoutHeight` used the **primary** monitor height, pushing the footer off-screen on a portrait display.",
  "",
  "1. Clamp height against the active monitor work area",
  "2. Add unit tests for narrow and portrait displays",
  "",
  "```ts",
  "export function clampPanelHeight(screenHeight: number, requested: number): number {",
  "  const safeMax = Math.max(240, Math.floor(screenHeight * 0.82)); // keep top bar and footer padding visible across portrait displays",
  "  return Math.min(safeMax, Math.max(180, requested));",
  "}",
  "```",
  "",
  "| Display | Before | After |",
  "|---|---|---|",
  "| Built-in screen | OK | OK |",
  "| External landscape | 24px too tall | Fits work area |",
  "| Portrait side screen | Footer clipped | Fully visible & scrollable |",
  "",
  "> Tip: You are in demo mode. Scroll up to load earlier messages, or tap “Full output” on the test run above.",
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
      id: `demo-en-old-${seq}`,
      seq,
      role: isUser ? "user" : "assistant",
      blocks: [
        {
          kind: "text",
          text: isUser
            ? `Earlier turn #${step}: check layout bounds for section ${step}.`
            : `Checked layout bounds for section ${step}; spacing and wrapping look clean.`,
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
    { role: "user", blocks: [{ kind: "text", text: "The sidebar footer gets clipped on my portrait monitor. Can you fix it and run the tests?" }] },
    {
      role: "assistant",
      model: "claude-sonnet",
      blocks: [
        { kind: "thinking", summary: "Locate where panel height is clamped, then check portrait and narrow-screen tests." },
        { kind: "text", text: "Sure, I will inspect the layout calculation first." },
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
        { kind: "toolResult", callId: "demo-edit", name: "Edit", output: "Updated src/layout/panel.ts", isError: false, truncated: false, added: 2, removed: 1 },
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
        { kind: "toolResult", callId: "demo-write", name: "Write", output: "Created tests/panel.spec.ts", isError: false, truncated: false, added: 3, removed: 0 },
        { kind: "toolResult", callId: "demo-test-run", name: "Bash", output: shortLog, isError: false, truncated: true, exitCode: 0, durationMs: 14_200 },
      ],
    },
    { role: "assistant", model: "claude-sonnet", blocks: [{ kind: "text", text: RICH_MARKDOWN }] },
  ];
  return [
    ...prefix,
    ...recent.map((row, index) => ({
      ...row,
      id: `demo-en-r-${baseSeq + index + 1}`,
      seq: baseSeq + index + 1,
      timestamp: now - (recent.length - index) * 25_000,
    })),
  ];
}

export function buildEnFixtures(now: number, clipBytes: number): DemoFixtures {
  const fullOutput = Array.from({ length: 120 }, (_, i) => `${String(i + 1).padStart(3, "0")} PASS layout/panel.spec.ts :: display bounds check #${i + 1} (${8 + (i % 9)} ms)`).join("\n");
  return {
    desktopName: "Sample Mac",
    phoneName: "Demo Phone",
    sessions: [
      { key: "claudeCode:demo-need", provider: "claudeCode", sessionId: "demo-need", title: "Fix portrait sidebar clipping", cwd: "/workspace/aurora-notes", phase: "waiting", light: "needs", updatedAt: now - 1 * MINUTE, remoteHost: null, listed: true, unseen: false, pendingApprovals: 2, lastReply: "Two actions are waiting for your approval." },
      { key: "codex:demo-ask", provider: "codex", sessionId: "demo-ask", title: "Draft autumn release notes", cwd: "/workspace/lantern-docs", phase: "waiting", light: "yourTurn", updatedAt: now - 5 * MINUTE, remoteHost: null, listed: true, unseen: false, pendingApprovals: 1, lastReply: "Two outline options are ready—which one do you prefer?" },
      { key: "cursor:demo-run", provider: "cursor", sessionId: "demo-run", title: "Refactor search bar and shortcut hints", cwd: "/workspace/pocket-studio", phase: "working", light: "working", updatedAt: now - 15_000, remoteHost: null, listed: true, unseen: false, turnStartedAt: now - 4 * MINUTE, lastReply: "Running component tests and checking keyboard focus…" },
      { key: "opencode:demo-done", provider: "opencode", sessionId: "demo-done", title: "Polish exported Markdown tables", cwd: "/workspace/lantern-docs", phase: "idle", light: "done", updatedAt: now - 48 * MINUTE, remoteHost: null, listed: true, unseen: false, lastReply: "All 36 unit tests passed." },
      { key: "gemini:demo-fail", provider: "gemini", sessionId: "demo-fail", title: "Rebuild offline glossary index", cwd: "/workspace/compass-cli", phase: "failed", light: "failed", updatedAt: now - 22 * MINUTE, remoteHost: null, listed: true, unseen: false, lastReply: "Build failed: input index is missing schemaVersion." },
    ],
    approvals: [
      {
        id: 1,
        kind: "permission",
        agent: "claudeCode",
        sessionId: "demo-need",
        cwd: "/workspace/aurora-notes",
        toolName: "Bash",
        toolInput: { command: LONG_COMMAND, description: "Build bundle and clean cache" },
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
              question: "Should we group the release notes by feature category or sort them by date?",
              options: [{ label: "Group by category" }, { label: "Sort by date" }],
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
        { id: "demo-en-a1", seq: 1, role: "user", blocks: [{ kind: "text", text: "Summarize the last two weeks of changes into crisp release notes." }], timestamp: now - 7 * MINUTE },
        { id: "demo-en-a2", seq: 2, role: "assistant", model: "codex-preview", blocks: [{ kind: "text", text: "The draft is grouped and ready. Which layout works better?\n\n- **A. By category**: New features, improvements, bug fixes\n- **B. Chronological**: Easiest to trace release by release" }], timestamp: now - 5 * MINUTE },
      ],
      "demo-done": [
        { id: "demo-en-d1", seq: 1, role: "user", blocks: [{ kind: "text", text: "Exported Markdown tables wrap awkwardly on narrow screens—can you tighten them up?" }], timestamp: now - 52 * MINUTE },
        { id: "demo-en-d2", seq: 2, role: "assistant", model: "opencode-fast", blocks: [{ kind: "text", text: "Updated column width calculations and horizontal scrolling. All 36 unit tests pass." }], timestamp: now - 48 * MINUTE },
      ],
      "demo-fail": [
        { id: "demo-en-f1", seq: 1, role: "user", blocks: [{ kind: "text", text: "Regenerate the offline glossary index." }], timestamp: now - 25 * MINUTE },
        { id: "demo-en-f2", seq: 2, role: "assistant", model: "gemini-pro", blocks: [{ kind: "error", message: "Index build failed: missing schemaVersion header. Add it to the source manifest and retry." }], timestamp: now - 22 * MINUTE },
      ],
    },
    fullToolOutput: fullOutput,
    todosToday: [
      { id: "demo-t1", title: "Pick autumn release notes layout", completed: false, createdAt: now - 2 * 60 * MINUTE, project: "Lantern", deadline: localDay(now + 2 * DAY) },
      { id: "demo-t2", title: "Try approving a request and editing a todo in demo mode", completed: false, createdAt: now - 90 * MINUTE, project: "Sample" },
      { id: "demo-t3", title: "Collect screenshots for next week's design review", completed: false, createdAt: now - 30 * MINUTE },
      { id: "demo-t4", title: "Verify Dynamic Type wrapping on small screens", completed: true, createdAt: now - 180 * MINUTE, project: "Aurora" },
    ],
    todosTomorrow: [
      { id: "demo-t5", title: "Double-check staging build checklist", completed: false, createdAt: now - 60 * MINUTE, project: "Aurora" },
    ],
    todosYesterday: [
      { id: "demo-t6", title: "Clean up legacy test fixtures", completed: true, createdAt: now - DAY, project: "Compass" },
    ],
    clips: [
      { id: "demo-c1", text: "https://example.com/aurora-notes/changelog", truncated: false, copiedAt: now - 2 * MINUTE, favorite: false, kind: "text" },
      { id: "demo-c2", text: "Clamp portrait sidebar height to 82% of the active display work area so footer buttons never clip. This longer sample shows line truncation and one-tap copy. ".repeat(2).trim(), truncated: true, copiedAt: now - 6 * MINUTE, favorite: false, kind: "text" },
      { id: "demo-c3", text: "", truncated: false, copiedAt: now - 12 * MINUTE, favorite: true, kind: "image", image: { width: 160, height: 90, bytes: clipBytes } },
      { id: "demo-c4", text: "const safeMax = Math.max(240, Math.floor(screenHeight * 0.82));", truncated: false, copiedAt: now - 25 * MINUTE, favorite: false, kind: "text" },
    ],
    files: [
      { id: "demo-f1", name: "release-notes-draft.md", isDir: false, size: 390, missing: false, content: "# Autumn Release Notes (Sample)\n\n- Improved narrow and portrait display layouts\n- Added full tool output viewer on mobile\n- Clearer multi-computer offline notices\n" },
      { id: "demo-f2", name: "layout-sketch.png", isDir: false, size: clipBytes, missing: false },
      { id: "demo-f3", name: "Design Assets", isDir: true, size: 0, missing: false },
      { id: "demo-f4", name: "old-archive.zip", isDir: false, size: 1_048_576, missing: true },
    ],
    tracks: [
      { title: "Harbor Breeze", artist: "Coastline Studio", sourceApp: "Music" },
      { title: "Midnight Synth Rain", artist: "Tape Notes", sourceApp: "Music" },
      { title: "Afternoon Coffee", artist: "Quiet Quartet", sourceApp: "Music" },
    ],
    actions: [
      { id: "demo-a1", title: { "zh-CN": "专注免打扰", en: "Focus mode" }, risk: "low", output: "Switched to focus mode (sample)" },
      { id: "demo-a2", title: { "zh-CN": "清理临时构建缓存", en: "Clean build cache" }, risk: "high", output: "Needs confirmation on computer" },
    ],
    windows: [
      { windowId: 101, app: "Calculator", title: "Calculator", focused: true, minimized: false, restricted: false, width: 320, height: 200 },
      { windowId: 102, app: "Terminal", title: "aurora-notes — shell", focused: false, minimized: false, restricted: false, width: 900, height: 600 },
      { windowId: 103, app: "Browser", title: "Sample Docs", focused: false, minimized: true, restricted: false, width: 1200, height: 800 },
      { windowId: 104, app: "Vault", title: "Password Vault", focused: false, minimized: false, restricted: true, width: 720, height: 540 },
    ],
    windowNodes: [
      { ref: "n1", role: "text field", name: "Result", value: "42", box: { x: 0.05, y: 0.2, w: 0.9, h: 0.18 }, actions: ["focus", "setValue"], enabled: true },
      { ref: "n2", role: "button", name: "7", box: { x: 0.06, y: 0.46, w: 0.2, h: 0.18 }, actions: ["press"], enabled: true },
      { ref: "n3", role: "button", name: "8", box: { x: 0.28, y: 0.46, w: 0.2, h: 0.18 }, actions: ["press"], enabled: true },
      { ref: "n4", role: "button", name: "Equals", box: { x: 0.72, y: 0.46, w: 0.2, h: 0.18 }, actions: ["press"], enabled: true },
    ],
    weatherTitle: "Clearbay",
    weatherItems: [
      { id: "w-now", title: "21° Partly cloudy", caption: "Light breeze, pleasant afternoon" },
      { id: "w-next", title: "Tomorrow 18° Sunny", caption: "Clear sky", action: { method: "refresh", label: "Refresh" } },
    ],
    auditDevices: ["Demo Phone", "Sample Tablet"],
    replyChunks: (prompt) => {
      const topic = prompt.trim().slice(0, 28) || "your message";
      return [
        `Got “${topic}”. `,
        "This is a simulated streaming reply ",
        "showing live text updates and stop support.",
        "\n\n",
        "1. Tap the red stop button anytime to **interrupt**\n",
        "2. Open the Approvals tab to approve or deny sample requests\n",
        "3. Connect your computer to sync real AI sessions live.",
      ];
    },
    approvalNote: (decision, toolName, message) => {
      const action = decision === "deny" ? "Denied" : decision === "allowSession" ? "Allowed for session" : "Approved";
      return `${action} ${toolName}${message ? ` (note: ${message})` : ""}`;
    },
    afterApprovalsReply: "All sample approvals have been handled and the session is now marked done.",
    stopNote: "Stopped this demo reply on request.",
  };
}
