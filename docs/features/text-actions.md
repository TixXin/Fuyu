# 划词动作条

在任意应用里选中一段文字，按一个快捷键，岛上列出能对它做的事：翻译、解释、总结、改写、存为待办、搜索、问 AI，以及插件加的文本动作。路线图阶段 3 的 3.2，任务 C191.3（#1337）。

## 用法

1. 设置 → AI 服务 →「用到 AI 的功能」里打开「划词动作条」（**默认关**）。翻译、解释、总结、改写用同一页「默认服务」或「按用途指定」（翻译 / 问答与改写）里配置的服务和模型（由内置插件 `ai-services` 提供，关闭快捷翻译不影响划词动作条），也可以改用本机模型。
2. 在别的应用里选中文字，按 `Alt+Shift+S`（Mac 上是 Option+Shift+S）。岛展开到「划词」页，上面是选中的文字，下面一排动作。快捷键在设置 → 快捷键里改。
3. 点动作，或者按动作上标的数字键（前九个）：
   - **翻译**：用「设置 › AI 服务」里的服务，结果是纯文本。
   - **解释 / 总结 / 改写**：走 AI 问答（`ai/v1`），回答逐字显示，按 Markdown 排版，标出「本地 / 云端」。没配好模型时这三个按钮不出现，下面提示去「设置 › AI 服务」。
   - **存为待办**：第一行做标题，整段（最多 1000 字）进备注。待办插件关着时不出现。
   - **搜索**：打开统一搜索，把文字（合成一行，最多 500 字）填进搜索框。统一搜索关着时不出现。
   - **问 AI**：打开岛上快问，把文字填进输入条，可以接着补一句再问。快问关着时不出现。
   - **插件动作**：排在内置动作后面，返回文字的显示在下面，没返回的只提示「已完成」。
4. 结果右上角可以复制。有结果时 Esc 先清掉结果，再按一次收起岛。

原来的「翻译选中文字」（`Ctrl+Alt+T`，岛上冒一行译文）不变，两个快捷键各管各的（用户 2026-12-01 定）。

## 取选中文字

和「翻译选中文字」同一套（`src/desktop/tauri/src/translation/selection.rs`）：Mac 先用辅助功能读前台应用的选中文字；读不到时，Mac 和 Windows 都发一次复制快捷键，读剪贴板后恢复原内容，并且不记进剪贴板历史。剪贴板存不全时不发复制键，窗口没变就再用辅助功能读一次，读不到时「划词」页说明没有取（命令的 `args.unsaved` 为 `true`）。顺序是**先取文字、再把焦点交给岛**，反过来复制快捷键就发到岛上了。这一步在 Rust 的插件快捷键分发里做（`plugin_kernel/keybindings.rs` 的 `CAPTURES_SELECTION`），文字随命令的 `args.text` 交给插件。

## 插件加文本动作

复用剪贴板动作接缝 `clipboardActions.register`，不另造一套。动作多一个可选字段 `surfaces`：

```js
ctx.inject(["clipboard.actions"], (inner) => {
  inner.clipboardActions.register({
    id: "shout",
    label: { zh: "喊出来", en: "Shout" },
    surfaces: ["clipboard", "selection"],
    match: (item) => item.kind === "text",
    run: ({ item, surface }) => item.text.toUpperCase(),
  });
});
```

- `surfaces` 缺省是 `["clipboard"]`，只在剪贴板里，现有剪贴板动作行为不变；写 `"selection"` 的出现在划词动作条。
- 在动作条里，`run` 拿到 `{ item: { id: "selection", kind: "text", text, … }, locale, surface: "selection" }`。返回字符串或 `{ text }` 时显示在动作条下面，其他返回值只提示「已完成」，抛错显示「这个动作没做成」。
- 剪贴板插件关着时这个接缝不存在，动作条里就没有插件动作。
- 和「动作」格式（[actions.md](../architecture/plugins/actions.md) 第六节）的 `selection` 入口对齐：内置插件 `actions` 替 `surfaces` 含 `selection`、要文字的动作各注册一项 `action:<动作 id>`（E84.2 起，E84.8 补测试），`match` 按动作的 `accepts`（含 `match`）判断，所以动作条里只出现对得上选中文字的动作；动作文件不用改。动作要填参数、密钥或要确认时，岛转到「动作」页问，问完原样重跑，结果显示在收起条上（[actions.md](../architecture/plugins/actions.md) 第十九节）。

## 不做的事

- 不在光标旁弹浮窗，动作条在岛上。
- 不替换原文（不自动粘贴回去），结果只能复制。
- 不存历史：换一段文字、收起岛都清空。

## 数据与实现

| 部分 | 位置 |
|---|---|
| 内置插件 `text-actions`（`defaultOff`）：命令 `open`、服务 `text-actions/v1` | `src/desktop/ui/features/text-actions/host/index.mjs`、`packages/plugin-services/src/services/textActions.mjs` |
| 岛上的「划词」页（`onDemand`） | `src/desktop/ui/features/text-actions/TextActionsPanel.tsx`、`ActionResultView.tsx`、`plugin/` |
| 有哪些动作、提示词、出错归类、待办标题 | `src/desktop/ui/features/text-actions/actions.ts` |
| 跑翻译、AI、插件动作 | `src/desktop/ui/features/text-actions/useTextActionRun.ts` |
| 插件动作的 `surfaces` | `src/desktop/ui/features/clipboard/host/actions.mjs` |
| 搜索带文字打开 | `search/v1` 的 `open({ query? })`（`src/desktop/ui/features/search/host/`） |
| 设置里的开关 | `src/desktop/ui/features/ai-services/AiPluginRow.tsx` |

不加 localStorage key。字段和契约见 [contracts.md](../architecture/contracts.md)「其他」里 C191.3 那条。
