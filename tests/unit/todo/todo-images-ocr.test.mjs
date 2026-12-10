import assert from "node:assert/strict";
import { test } from "node:test";
import { todoNote, todoTitle } from "../../../src/desktop/ui/features/todos/host/screenshotActions.mjs";
import { planNewTodoAddition } from "../../../src/desktop/ui/features/todos/newTodoDefaults.ts";
import { MAX_TODO_NOTE_LENGTH } from "../../../src/desktop/ui/features/todos/normalize.ts";
import {
  applyOcrToComposerDraft,
  buildSplitImageTasks,
  droppedNoteImages,
  composerFallbackTitle,
  composerProjectPrefix,
  composeTodoNote,
  extractOcrTodoFields,
  formatNoteImage,
  MAX_OCR_TITLE_CHARS,
  noteImagePaths,
  rebuildOcrDraftNote,
  removeNoteImageTag,
  stripNoteImages,
  unreferencedNoteImages,
} from "../../../src/desktop/ui/features/todos/noteImages.ts";
import { normalizeScheduledTodo, toTodoItems } from "../../../src/desktop/ui/features/todos/schedule.ts";

test("stripNoteImages hides markdown image paths while preserving user note text", () => {
  const onlyImages = "![截图](</kept/a.png>) ![Screenshot](</kept/b.png>)";
  assert.equal(stripNoteImages(onlyImages), "");
  const mixed = "周五前确认预算 ![截图](</kept/a.png>) 记得抄送财务 ![截图](</kept/b.PNG>)";
  assert.equal(stripNoteImages(mixed), "周五前确认预算 记得抄送财务");
  const multiline = "第一行\n![截图](</kept/a.png>)\n第二行";
  assert.equal(stripNoteImages(multiline), "第一行\n第二行");
});

test("composeTodoNote keeps all image tags intact even when OCR note text exceeds MAX_TODO_NOTE_LENGTH", () => {
  const longText = "群消息详情：请核对华东区四季度差旅报销单与预算表。".repeat(60);
  const paths = ["/Users/demo/Library/Application Support/com.tixxin.fuyu/screenshots/kept/shot_1.png", "/Users/demo/Library/Application Support/com.tixxin.fuyu/screenshots/kept/shot_2.png"];
  const composed = composeTodoNote(longText, paths, "截图");
  assert.ok([...composed].length <= MAX_TODO_NOTE_LENGTH);
  assert.deepEqual(noteImagePaths(composed), paths);
  assert.ok(stripNoteImages(composed).startsWith("群消息详情："));
  assert.ok(stripNoteImages(composed).endsWith("…"));
});

test("formatNoteImage strips unsafe angle brackets and newlines from paths", () => {
  assert.equal(formatNoteImage("/kept/a<b>\n.png", "截图"), "![截图](</kept/ab.png>)");
});

test("extractOcrTodoFields and screenshotActions share the exact same 80-char title limit and note builder", () => {
  assert.deepEqual(extractOcrTodoFields(""), { title: "", note: "" });
  assert.deepEqual(extractOcrTodoFields("   \n  "), { title: "", note: "" });
  assert.deepEqual(extractOcrTodoFields("下午三点提交季度报告"), {
    title: "下午三点提交季度报告",
    note: "",
  });

  const groupChat = "王经理 10:02\n麻烦今天下午把 Q4 预算表发一下\n顺便核对华东区差旅明细";
  const parsedChat = extractOcrTodoFields(groupChat);
  assert.equal(parsedChat.title, "王经理 10:02 · 麻烦今天下午把 Q4 预算表发一下");
  assert.equal(parsedChat.note, "王经理 10:02 · 麻烦今天下午把 Q4 预算表发一下 · 顺便核对华东区差旅明细");

  const veryLongSingleLine = "紧急任务：".concat("核对合同条款并反馈法务修订意见".repeat(10));
  const parsedLong = extractOcrTodoFields(veryLongSingleLine);
  assert.equal([...parsedLong.title].length, MAX_OCR_TITLE_CHARS);
  assert.ok(parsedLong.title.endsWith("…"));
  assert.equal(parsedLong.note, veryLongSingleLine);
  assert.equal(todoTitle({ text: veryLongSingleLine, locale: "zh-CN" }), parsedLong.title);
  assert.equal(todoNote({ path: "/kept/shot.png", text: veryLongSingleLine, locale: "zh-CN" }), composeTodoNote(parsedLong.note, ["/kept/shot.png"], "截图"));
});

test("applyOcrToComposerDraft preserves inline #project prefix, avoids overwriting typed title, and falls back when image has no text", () => {
  const fromEmpty = applyOcrToComposerDraft({
    draft: "",
    draftNote: "",
    ocrText: "产品群 14:20\n修复登录页验证码倒计时问题\n今晚发测试包",
    fallbackTitle: "图片待办 14:20",
  });
  assert.equal(fromEmpty.draft, "产品群 14:20 · 修复登录页验证码倒计时问题");
  assert.equal(fromEmpty.draftNote, "产品群 14:20 · 修复登录页验证码倒计时问题 · 今晚发测试包");

  const withProject = applyOcrToComposerDraft({ draft: "#研发 ", draftNote: "", ocrText: "排查线上接口超时告警", fallbackTitle: "图片待办 14:20" });
  assert.equal(withProject.draft, "#研发 排查线上接口超时告警");
  assert.equal(withProject.draftNote, "");

  const withExistingTitle = applyOcrToComposerDraft({ draft: "跟进客户反馈", draftNote: "", ocrText: "报错提示：订单状态未同步", fallbackTitle: "图片待办 14:20" });
  assert.equal(withExistingTitle.draft, "跟进客户反馈");
  assert.equal(withExistingTitle.draftNote, "报错提示：订单状态未同步");

  const noTextImage = applyOcrToComposerDraft({ draft: "", draftNote: "", ocrText: "", fallbackTitle: "图片待办 10:02" });
  assert.equal(noTextImage.draft, "图片待办 10:02");
  assert.equal(noTextImage.draftNote, "");
});

test("composerFallbackTitle and rebuildOcrDraftNote preserve #project prefix and drop removed image OCR text", () => {
  assert.equal(composerProjectPrefix("#运维 核对告警"), "#运维 ");
  assert.equal(composerProjectPrefix("核对告警"), "");
  assert.equal(composerFallbackTitle("#运维 ", { text: "", lastModified: new Date(2026, 10, 20, 10, 2).getTime() }, "图片待办"), "#运维 图片待办 10:02");
  assert.equal(composerFallbackTitle("已有标题", { text: "新文字", lastModified: 0 }, "图片待办"), undefined);

  const img1 = { text: "王经理 10:02\n核对预算\n附表" };
  const img2 = { text: "李工 10:15\n排查登录超时" };
  assert.equal(rebuildOcrDraftNote("王经理 10:02 · 核对预算", [img1, img2]), "王经理 10:02 · 核对预算 · 附表 · 李工 10:15 · 排查登录超时");
  assert.equal(rebuildOcrDraftNote("王经理 10:02 · 核对预算", [img1]), "王经理 10:02 · 核对预算 · 附表");
  assert.equal(rebuildOcrDraftNote("排查登录超时", [{ text: "排查登录超时" }]), "");
  assert.equal(rebuildOcrDraftNote("王经理 10:02 · 核对预算", []), "");
});

test("buildSplitImageTasks orders tasks by image time while stamping createdAt from Date.now() instead of old file mtime", () => {
  const now = 1_796_438_000_000;
  const oldLaterFileMtime = new Date(2026, 5, 10, 14, 15).getTime();
  const oldEarlierFileMtime = new Date(2026, 5, 10, 9, 5).getTime();
  const tasks = buildSplitImageTasks(
    "#客户跟进 旧草稿",
    [
      { path: "/kept/shot_b.png", text: "张总 14:15\n确认合同盖章", lastModified: oldLaterFileMtime },
      { path: "/kept/shot_a.png", text: "", lastModified: oldEarlierFileMtime },
    ],
    { fallbackPrefix: "图片待办", imageLabel: "截图" },
    now,
  );
  assert.equal(tasks.length, 2);
  assert.equal(tasks[0].title, "#客户跟进 图片待办 09:05");
  assert.equal(tasks[0].note, "![截图](</kept/shot_a.png>)");
  assert.equal(tasks[0].createdAt, now);
  assert.equal(tasks[1].title, "#客户跟进 张总 14:15 · 确认合同盖章");
  assert.equal(tasks[1].note, "![截图](</kept/shot_b.png>)");
  assert.equal(tasks[1].createdAt, now + 1);
});

test("planNewTodoAddition schedules future-dated image/note todos instead of dropping them into today, and always clears draftDate", () => {
  const futureWithImage = planNewTodoAddition({
    rawTitle: "图片待办 10:02",
    defaultProject: "工作",
    targetDateInput: "2026-12-08",
    currentTodoDate: "2026-12-05",
    inlineSyntax: true,
    defaultPriority: "medium",
    note: "王经理 10:02 · 核对预算 ![截图](</kept/future.png>)",
    createdAt: 1000,
  });
  assert.deepEqual(futureWithImage, {
    kind: "schedule",
    title: "图片待办 10:02",
    date: "2026-12-08",
    project: "工作",
    tags: { priority: "medium" },
    note: "王经理 10:02 · 核对预算 ![截图](</kept/future.png>)",
    createdAt: 1000,
    clearDraftTodo: true,
    clearDraftDate: true,
  });

  const normalized = normalizeScheduledTodo({
    id: "s-img",
    title: futureWithImage.title,
    date: futureWithImage.date,
    createdAt: 1000,
    project: futureWithImage.project,
    note: futureWithImage.note,
  });
  assert.equal(normalized?.note, "王经理 10:02 · 核对预算 ![截图](</kept/future.png>)");
  assert.equal(toTodoItems([normalized])[0].note, "王经理 10:02 · 核对预算 ![截图](</kept/future.png>)");
});

test("unreferencedNoteImages only marks kept files for removal when no todo, schedule, daily note, or archive still points to them", () => {
  const candidates = ["/kept/orphan.png", "/kept/in_todo.png", "/kept/in_sched.png", "/kept/in_daily.png", "/kept/in_archive.png"];
  const orphans = unreferencedNoteImages(candidates, {
    todos: [{ note: "保留 ![截图](</kept/in_todo.png>)" }],
    scheduled: [{ note: "明日 ![截图](</kept/in_sched.png>)" }],
    dailyNote: "今日记录\n![截图](</kept/in_daily.png>)",
    archives: [{ todos: [{ note: "旧记录 ![截图](</kept/in_archive.png>)" }], dailyNote: "" }],
  });
  assert.deepEqual(orphans, ["/kept/orphan.png"]);
});

test("removeNoteImageTag drops standalone image lines and keeps sibling text or images intact", () => {
  const note = "第一行\n![截图](</kept/a(1).png>)\n  - 重点 ![截图](</kept/b.png>) ![截图](</kept/c.png>)\n最后一行";
  const afterA = removeNoteImageTag(note, "/kept/a(1).png");
  assert.equal(afterA, "第一行\n  - 重点 ![截图](</kept/b.png>) ![截图](</kept/c.png>)\n最后一行");
  const afterB = removeNoteImageTag(afterA, "/kept/b.png");
  assert.equal(afterB, "第一行\n  - 重点 ![截图](</kept/c.png>)\n最后一行");
});

test("droppedNoteImages finds kept files a todo, schedule or expired archive stopped pointing to, but never ones still referenced", () => {
  const shot = (path) => `![截图](<${path}>)`;
  const todos = [
    { id: "a", note: `看日志 ${shot("/kept/a.png")}` },
    { id: "b", note: shot("/kept/shared.png") },
  ];
  const scheduled = [{ id: "s", note: shot("/kept/s.png") }];
  const archives = [
    { date: "2026-11-02", todos: [{ note: shot("/kept/old.png") }], dailyNote: shot("/kept/old-day.png") },
    { date: "2026-11-03", todos: [], dailyNote: shot("/kept/kept-day.png") },
  ];
  const before = { todos, scheduled, dailyNote: shot("/kept/shared.png"), archives };

  assert.deepEqual(droppedNoteImages(before, { ...before, todos: todos.filter((todo) => todo.id !== "a") }), ["/kept/a.png"]);
  assert.deepEqual(droppedNoteImages(before, { ...before, todos: [todos[0], { id: "b", note: "换了文字" }] }), []);
  assert.deepEqual(droppedNoteImages(before, { ...before, todos: [{ id: "a", note: shot("/kept/new.png") }, todos[1]] }), ["/kept/a.png"]);
  assert.deepEqual(droppedNoteImages(before, { ...before, scheduled: [], todos: [...todos, { id: "s", note: shot("/kept/s.png") }] }), []);
  assert.deepEqual(droppedNoteImages(before, { ...before, dailyNote: "剪切了图片" }), []);
  assert.deepEqual(droppedNoteImages(before, { ...before, archives: [archives[1]] }), ["/kept/old.png", "/kept/old-day.png"]);
  assert.deepEqual(droppedNoteImages(before, { ...before, archives: [{ ...archives[0], todos: [] }, archives[1]] }), ["/kept/old.png"]);
  assert.deepEqual(droppedNoteImages(before, before), []);
});

test("droppedNoteImages keeps the pictures of an expiring archive that was saved as Markdown, which still points at them", () => {
  const shot = (path) => `![截图](<${path}>)`;
  const saved = { date: "2026-11-02", todos: [{ note: shot("/kept/exported.png") }], dailyNote: shot("/kept/exported-day.png"), savedToDisk: true };
  const filed = { date: "2026-11-03", todos: [{ note: shot("/kept/filed.png") }], dailyNote: "", savedToDisk: false, filePath: "/notes/2026-11-03.md" };
  const local = { date: "2026-11-04", todos: [{ note: shot("/kept/local.png") }], dailyNote: "", savedToDisk: false };
  const before = { todos: [], scheduled: [], dailyNote: "", archives: [saved, filed, local] };
  assert.deepEqual(droppedNoteImages(before, { ...before, archives: [] }), ["/kept/local.png"]);
});
