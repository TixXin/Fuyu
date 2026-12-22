import { act, StrictMode, useState, type CSSProperties, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import type { FileShelfItem } from "../../../src/desktop/ui/features/file-shelf/api";
import { FileShelfPanel } from "../../../src/desktop/ui/features/file-shelf/FileShelfPanel";
import type { FileShelfController } from "../../../src/desktop/ui/features/file-shelf/useFileShelf";
import type { MessageLayout } from "../../../src/desktop/ui/features/messages/feed/messageLayout";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import type { MailSnapshot } from "../../../src/desktop/ui/features/messages/mail/api";
import { MessagesPanel, type MessageView } from "../../../src/desktop/ui/features/messages/Messages";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import type { TodoArchive, TodoNote, TodoPageMode, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import type { IslandFeatures } from "../../../src/desktop/ui/windows/island/features";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { animationsDone, until } from "../shared/pollUntil";

const NOW = Date.now();
const noop = () => {};

const MAILBOX: MailSnapshot = {
  revision: 1, email: "demo@qq.com", configured: true, enabled: true, syncing: false,
  status: "connected", unreadCount: 1, lastSyncedAt: NOW, error: null,
  items: [{ id: "m1", uid: 1, sender: "GitHub", subject: "发布包构建完成", receivedAt: NOW - 60_000, unread: true }],
};

export function subviewIpcMock(command: string, payload?: unknown) {
  const args = (payload ?? {}) as Record<string, unknown>;
  switch (command) {
    case "get_qq_mail_state": return [MAILBOX];
    case "read_qq_mail": return { id: String(args.messageId ?? "m1"), attachments: [], contentType: "text/html", content: '<p>所有平台构建产物已上传 <a href="https://example.com/build">查看详情</a></p>' };
    case "get_qq_notification_state":
      return {
        revision: 1, enabled: true, status: "listening", error: null,
        items: [
          { id: "qq:1", title: "设计讨论组", body: "空白点击分级返回体验确认", createdAt: NOW - 30_000 },
          { id: "qq:2", title: "阿杰", body: "下午评审记得参加", createdAt: NOW - 120_000 },
        ],
      };
    case "get_wechat_reminder_state":
      return { revision: 1, enabled: true, status: "listening", pending: false, lastAttentionAt: null, error: null, message: null, items: [] };
    case "get_im_sources_state": return [];
    case "get_agent_hooks_state": return { claudeCode: "current", codex: "current", cursor: "absent", scriptsOutdated: false };
    case "list_agent_effort_labels": return {};
    default: return undefined;
  }
}

const ARCHIVES: TodoArchive[] = [
  { date: "2026-11-08", todos: [{ id: "a1", title: "整理版本发布说明", completed: true, createdAt: 0 }], dailyNote: "复盘通过", savedAt: 0, savedToDisk: true },
];

const SHELF_ITEMS: FileShelfItem[] = [
  { id: "s1", path: "D:\\Work\\design.fig", name: "design.fig", isDir: false, size: 12_400, addedAt: NOW, pinned: false, missing: false, unreachable: false },
  { id: "s2", path: "D:\\Work\\notes.md", name: "notes.md", isDir: false, size: 2_048, addedAt: NOW, pinned: false, missing: false, unreachable: false },
];

const SHELF_CONTROLLER: FileShelfController = {
  items: SHELF_ITEMS, error: null, busy: false, notice: null, leftOut: [], recentDrop: null,
  refresh: async () => {}, addPaths: async () => {}, startDrag: async () => {}, isDraggingOut: () => false,
  remove: async () => {}, togglePin: async () => {}, clear: async () => {}, copy: async () => true, open: async () => {}, reveal: async () => {},
  convertImage: async () => true, packZip: async () => true, quickLook: async () => "ok", share: async () => "ok",
};

const AGENT_SESSIONS: AgentSessionSummary[] = [
  {
    provider: "claudeCode", sessionId: "s-1", cwd: "E:\\Projects\\fuyu", title: "空白点击分级返回",
    model: "Opus 5.5", effort: "medium", phase: "running", updatedAt: NOW - 20_000, turnStartedAt: NOW - 100_000,
    permissionMode: "auto", host: null, lastMessage: "正在核对二级视图返回逻辑。",
  },
  {
    provider: "codex", sessionId: "s-2", cwd: "E:\\Projects\\blog", title: "清理构建脚本",
    model: "gpt-6", effort: null, phase: "completed", updatedAt: NOW - 600_000, turnStartedAt: null,
    permissionMode: "default", host: null, lastMessage: "已完成。",
  },
];

type HarnessContext = {
  root: HTMLElement;
  features: IslandFeatures;
  check: (condition: unknown, label: string) => void;
  pressAt: (x: number, y: number) => Promise<Element>;
  centerSpot: (element: Element) => { x: number; y: number };
  describe: (element: Element | null) => string;
};

function ShellFrame({ features, width = 560, onCollapse, children }: { features: IslandFeatures; width?: number; onCollapse: () => void; children: ReactNode }) {
  return (
    <div className="stage stage--expanded" style={{ "--expanded-island-width": `${width}px` } as CSSProperties}>
      <IslandShell
        mode="expanded" page="todo" isTucked={false} isDetached={true} showTitle={false}
        showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled" features={features}
        onOpenPage={noop} onPageChange={noop} onWindowDragStart={noop} onCollapse={onCollapse}
        onResetPosition={noop} minimizesToTray onMinimize={noop} onOpenSettings={noop} onOpenTranslator={noop} onTuck={noop} onReveal={noop}
        pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}
      >
        {children}
      </IslandShell>
    </div>
  );
}

function StatefulTodoFixture({ initialMode }: { initialMode: TodoPageMode }) {
  const [pageMode, setPageMode] = useState<TodoPageMode>(initialMode);
  const [selectedArchive, setSelectedArchive] = useState<TodoArchive | null>(initialMode === "review" ? ARCHIVES[0] : null);
  const [notes, setNotes] = useState<TodoNote[]>([
    { id: "n1", title: "会议纪要", content: "确认交互细节", createdAt: NOW - 10_000, modifiedAt: NOW - 5_000 },
  ]);
  const todoProps: TodoPageProps = {
    todos: [{ id: "t1", title: "待办一", completed: false, createdAt: 0 }],
    dailyNote: "", notes, draft: "", activeTodoId: null, currentDate: "2026-11-09", pageMode,
    archives: ARCHIVES, selectedArchive, saveState: "idle", enableTodoReorder: false, scrollStartRows: 5, draftDate: null, scheduledTodos: [],
    onDraftChange: noop, onDraftDateChange: noop, onAddTodo: () => false, projects: [], canCreateProject: false, onCreateProject: () => undefined,
    onShowUpcoming: () => setPageMode("upcoming"), onDeleteScheduledTodo: noop, onTagScheduledTodo: noop,
    onToggleTodo: noop, onUpdateTodo: noop, onTagTodo: noop, onStartTodo: noop, onDeleteTodo: noop, onReorderTodo: noop, onSaveToday: noop,
    onShowArchive: () => { setSelectedArchive(null); setPageMode("archive"); },
    onShowDaily: () => setPageMode("daily"), onShowToday: () => setPageMode("today"), onDailyNoteChange: noop,
    onSelectArchive: (date) => {
      const found = ARCHIVES.find((entry) => entry.date === date) ?? null;
      setSelectedArchive(found);
      if (found) setPageMode("review");
    },
    onCreateNote: (content = "") => {
      const created: TodoNote = { id: `n-${notes.length + 1}`, content, createdAt: NOW, modifiedAt: NOW };
      setNotes((prev) => [created, ...prev]);
      return created;
    },
    onUpdateNote: (id, content) => setNotes((prev) => prev.map((item) => (item.id === id ? { ...item, content } : item))),
    onUpdateNoteTitle: (id, title) => setNotes((prev) => prev.map((item) => (item.id === id ? { ...item, title } : item))),
    onTogglePinNote: (id) => setNotes((prev) => prev.map((item) => (item.id === id ? { ...item, pinned: !item.pinned } : item))),
    onDeleteNote: (id) => setNotes((prev) => prev.filter((item) => item.id !== id)),
  };
  return <TodoIslandPage {...todoProps} />;
}

function MessagesFixture({ layout }: { layout?: MessageLayout }) {
  const [source, setSource] = useState<MessageView>("qq");
  const mail = useMail(false);
  const qqNotifications = useQQNotifications(false);
  const wechatReminders = useWeChatReminders(false);
  return (
    <MessagesPanel
      source={source} layout={layout} enabledSources={{ qq: true, wechat: true, qqMail: true }}
      onSourceChange={(next) => { mail.closeReader(); setSource(next); }}
      qqMail={mail} qqNotifications={qqNotifications} wechatReminders={wechatReminders}
    />
  );
}

export async function runBlankSubviewChecks({ root, features, check, pressAt, centerSpot, describe }: HarnessContext) {
  const find = <T extends Element = HTMLElement>(selector: string) => root.querySelector<T>(selector);
  let collapses = 0;
  const reactRoot = createRoot(root);
  const mount = async (node: ReactNode, width = 560) => {
    collapses = 0;
    await act(async () => {
      reactRoot.render(<StrictMode><ShellFrame features={features} width={width} onCollapse={() => { collapses += 1; }}>{node}</ShellFrame></StrictMode>);
    });
    check(await until(() => find("#island-panel[aria-hidden='false']") && animationsDone(root), 4000), "测试壳展开就绪");
  };
  const panelBlankSpot = () => {
    const box = find("#island-panel")!.getBoundingClientRect();
    return { x: Math.round(box.left + 28), y: Math.round(box.bottom - 18) };
  };
  const headerCollapseSpot = () => {
    const header = find(".island__header")!.getBoundingClientRect();
    const target = find(".island__collapse-target")!.getBoundingClientRect();
    return { x: Math.round(target.left + 16), y: Math.round(header.top + header.height / 2) };
  };

  try {
    await mount(<StatefulTodoFixture key="archive" initialMode="archive" />);
    check(await until(() => Boolean(find(".todo-island__archive-day"))), "待办归档列表已渲染");
    const archiveSpot = centerSpot(find(".todo-island__archive-day")!);
    await pressAt(archiveSpot.x, archiveSpot.y);
    check(await until(() => Boolean(find(".todo-island--review .todo-island__back"))), "点击归档日期进入归档详情子视图");

    const reviewBlank = await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(Boolean(find(".todo-island--archive")) && !find(".todo-island__back"), `归档详情下点面板空白返回归档列表（${describe(reviewBlank)}）`);
    check(collapses === 0, "归档详情下点面板空白不收起岛");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(collapses === 1, "回到归档列表后再点面板空白正常收起岛");
    collapses = 0;

    await pressAt(archiveSpot.x, archiveSpot.y);
    check(await until(() => Boolean(find(".todo-island--review .todo-island__back"))), "再次进入归档详情子视图");
    await pressAt(headerCollapseSpot().x, headerCollapseSpot().y);
    check(Boolean(find(".todo-island--archive")) && collapses === 0, "归档详情下点页头空白同样只返回归档列表不收起岛");

    await mount(<StatefulTodoFixture key="daily" initialMode="daily" />);
    check(await until(() => Boolean(find(".todo-notes__open"))), "待办笔记列表已渲染");
    await pressAt(centerSpot(find(".todo-notes__open")!).x, centerSpot(find(".todo-notes__open")!).y);
    check(await until(() => Boolean(find(".todo-notes--editing"))), "点击笔记进入笔记编辑子视图");

    const editorBar = find(".todo-notes__editor-bar")!.getBoundingClientRect();
    await pressAt(Math.round(editorBar.left + editorBar.width / 2), Math.round(editorBar.top + editorBar.height / 2));
    check(!find(".todo-notes--editing") && Boolean(find(".todo-notes__open")), "笔记编辑下点顶栏空白返回笔记列表");
    check(collapses === 0, "笔记编辑下点空白不收起岛");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(collapses === 1, "回到笔记列表后再点空白正常收起岛");

    await mount(<FileShelfPanel shelf={SHELF_CONTROLLER} isDropTarget={false} revealOnDoubleClick={false} />);
    check(await until(() => Boolean(find(".shelf-list [role='listitem']"))), "文件中转站列表已渲染");
    const rowBox = find(".shelf-list [role='listitem']")!.getBoundingClientRect();
    await pressAt(Math.round(rowBox.left + 40), Math.round(rowBox.top + rowBox.height / 2));
    check(await until(() => Boolean(find(".shelf-list [role='listitem'][aria-selected='true']"))), "点击文件行进入选中态");

    const shelfListBox = find(".shelf-list")!.getBoundingClientRect();
    const listBlank = { x: Math.round(shelfListBox.left + shelfListBox.width / 2), y: Math.round(shelfListBox.bottom - 12) };
    const shelfBlankTarget = await pressAt(listBlank.x, listBlank.y);
    check(shelfBlankTarget === find(".shelf-list"), `点到文件中转站列表下方空白（${describe(shelfBlankTarget)}）`);
    check(!find(".shelf-list [role='listitem'][aria-selected='true']"), "点文件中转站列表空白清空选区");
    check(collapses === 0, "清空文件中转站选区时不连带收起岛");

    await pressAt(listBlank.x, listBlank.y);
    check(collapses === 1, "文件中转站无选区时再点列表空白正常收起岛");

    await mount(<MessagesFixture layout="board" />);
    check(await until(() => Boolean(find(".board-column button"))), "消息聚合看板已渲染");
    const detailTrigger = [...root.querySelectorAll<HTMLButtonElement>(".board-column button")].find((btn) => !btn.closest("[role='listitem']"))
      ?? find<HTMLButtonElement>(".feed-head .feed-tools button:last-child")!;
    if (detailTrigger.getAttribute("aria-haspopup") === "menu") {
      await pressAt(centerSpot(detailTrigger).x, centerSpot(detailTrigger).y);
      check(await until(() => Boolean(document.querySelector(".row-menu [role='menuitem']"))), "打开消息更多菜单");
      const openDetailsItem = document.querySelector<HTMLButtonElement>(".row-menu [role='menuitem']")!;
      await pressAt(centerSpot(openDetailsItem).x, centerSpot(openDetailsItem).y);
    } else {
      await pressAt(centerSpot(detailTrigger).x, centerSpot(detailTrigger).y);
    }
    check(await until(() => Boolean(find(".message-feed-back"))), "进入消息单来源详情子视图");

    const mailTab = find<HTMLButtonElement>(".message-sources button[aria-label*='邮箱'], .message-sources button:nth-child(3)")!;
    await pressAt(centerSpot(mailTab).x, centerSpot(mailTab).y);
    check(await until(() => Boolean(find("button[data-mail-id='m1']"))), "切换到邮箱来源列表");
    await pressAt(centerSpot(find("button[data-mail-id='m1']")!).x, centerSpot(find("button[data-mail-id='m1']")!).y);
    check(await until(() => Boolean(find(".qq-mail-back") && find(".qq-mail-body a"))), "点开邮件进入邮件阅读详情");

    const mailLink = find(".qq-mail-body a")!;
    const linkSpot = centerSpot(mailLink);
    await act(async () => {
      mailLink.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: linkSpot.x, clientY: linkSpot.y }));
    });
    check(await until(() => Boolean(document.querySelector(".qq-mail-link-menu[role='menu']"))), "邮件详情中右键链接打开菜单");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(!document.querySelector(".qq-mail-link-menu[role='menu']") && Boolean(find(".qq-mail-back")) && collapses === 0, "菜单打开时点空白只关闭菜单，留在邮件详情且不收起岛");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(!find(".qq-mail-back") && Boolean(find(".message-feed-back")) && collapses === 0, "菜单关闭后再点空白从邮件阅读退回邮件列表且不收起岛");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(!find(".message-feed-back") && Boolean(find(".board-layout")) && collapses === 0, "第二次点空白从单来源详情退回聚合消息视图且不收起岛");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(collapses === 1, "回到聚合消息顶层后再点空白正常收起岛");

    await mount(<MessagesFixture layout="reader" />, 400);
    check(await until(() => Boolean(find(".reader-item"))), "窄屏阅读器消息列表已渲染");
    await pressAt(centerSpot(find(".reader-item")!).x, centerSpot(find(".reader-item")!).y);
    check(await until(() => Boolean(find(".reader-layout[data-picked] .reader-detail__back"))), "窄屏点击消息进入阅读详情子视图");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(!find(".reader-layout[data-picked]") && collapses === 0, "窄屏阅读详情下点空白退回消息列表且不收起岛");

    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(collapses === 1, "窄屏阅读器回到列表后再点空白收起岛");

    await mount(<MessagesFixture layout="reader" />, 560);
    check(await until(() => Boolean(find(".reader-item"))), "宽屏阅读器三栏视图已渲染");
    await pressAt(centerSpot(find(".reader-item")!).x, centerSpot(find(".reader-item")!).y);
    await pressAt(panelBlankSpot().x, panelBlankSpot().y);
    check(collapses === 1, "宽屏阅读器三栏同屏下点普通消息后再点空白照一级页面收起岛");

    await mount(<AgentSessionsPanel sessions={AGENT_SESSIONS} view="split" sort="recent" group="none" hostDisplay="off" />, 400);
    check(await until(() => Boolean(find(".agent-split__item"))), "窄屏 Agent 分栏列表已渲染");
    await pressAt(centerSpot(find(".agent-split__item")!).x, centerSpot(find(".agent-split__item")!).y);
    check(await until(() => Boolean(find(".agent-view--split-detail .agent-split__back"))), "窄屏点击会话进入 Agent 详情子视图");

    const agentBackBox = find(".agent-split__back")!.getBoundingClientRect();
    const agentDetailBlank = await pressAt(Math.round(agentBackBox.right + 40), Math.round(agentBackBox.top + agentBackBox.height / 2));
    check(!find(".agent-view--split-detail") && collapses === 0, `窄屏 Agent 详情下点空白退回会话列表且不收起岛（${describe(agentDetailBlank)}）`);

    const masterBox = find(".agent-split__master")!.getBoundingClientRect();
    await pressAt(Math.round(masterBox.left + masterBox.width / 2), Math.round(masterBox.bottom - 16));
    check(collapses === 1, "窄屏 Agent 回到会话列表后再点空白收起岛");

    await mount(<AgentSessionsPanel sessions={AGENT_SESSIONS} view="split" sort="recent" group="none" hostDisplay="off" />, 560);
    check(await until(() => Boolean(find(".agent-split__item"))), "宽屏 Agent 双栏视图已渲染");
    await pressAt(centerSpot(find(".agent-split__item")!).x, centerSpot(find(".agent-split__item")!).y);
    const wideMasterBox = find(".agent-split__master")!.getBoundingClientRect();
    await pressAt(Math.round(wideMasterBox.left + wideMasterBox.width / 2), Math.round(wideMasterBox.bottom - 16));
    check(collapses === 1, "宽屏 Agent 双栏同屏下点会话后再点空白照一级页面收起岛");
  } finally {
    await act(async () => { reactRoot.unmount(); });
  }
}
