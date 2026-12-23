# 提词器 · Teleprompter

`@fuyu/teleprompter` · 浮屿官方插件 · Windows / macOS

在刘海下方平稳滚动讲稿，开会、演示或录屏时对着镜头顺畅念词。

## 装好后在哪里

- **岛的展开页**：多出「提词器」一页，在顶部刘海下方显示当前讲稿，附带播放/暂停、回到开头、调速和调字号快捷控制。
- **收起条**（默认关闭）：在设置里开启后显示当前讲稿进度，点一下直接打开提词器页。
- **独立窗口**：提词器页右上角点「在独立窗口打开」，讲稿移到一个置顶的小窗口里滚动，可以拖到摄像头旁边、拉大拉小；岛上那一页变成遥控器，播放、调速照常用，点「收回到岛上」关掉窗口。
- **设置 → 插件 → 提词器**：管理多份讲稿和全部滚动、显示与收起条设置。

## 怎么用

1. 首次安装自带两份示例讲稿，展开岛屿切到「提词器」即可直接试滚动；在设置里新建、编辑、排序或切换自己的讲稿。
2. 点「播放」开始自动滚动，点「暂停」随时停下；点回到开头图标回到第一行。
3. 滚动中或暂停时都可直接用滚轮手动微调位置，点击底部细进度条可跳到讲稿任意位置。
4. 鼠标移入提词区会自动暂缓滚动，方便即兴补充，移开后继续；焦点在提词区时支持空格播放/暂停、`↑` `↓` 逐行微调、`[` `]` 调速、`-` `+` 调字号、`R` 回到开头。
5. 可在 设置 → 快捷键 为「打开提词器」「在独立窗口打开」「开始或暂停滚动」「回到讲稿开头」绑定快捷键。

## 设置

**讲稿**

- 讲稿列表：新建、编辑、删除、上下排序、点选设为当前讲稿，显示字数与预计滚完要多久（按字号、行距和速度估算），一屏放得下的写「不用滚动」。最多 50 份，单份最多 20,000 字。

**滚动**

- **滚动速度**：12–120 px/s，默认 32 px/s，提供慢 / 适中 / 较快 / 快速四档与滑块微调。
- **开始前倒数**：直接开始（默认）/ 3 秒 / 5 秒。
- **鼠标移入讲稿区时自动暂停**：默认开。
- **滚到底部后自动回到开头循环**：默认关。

**显示**

- **字号**：14 / 16（默认）/ 18 / 20 / 22 px（岛上支持 13–24 px 逐像素微调）。
- **行距**：紧凑 / 标准（默认）/ 宽松。
- **可见行数**：3 / 4（默认）/ 5 / 6 行。
- **对齐方式**：居中（默认）/ 左对齐。
- **显示阅读焦点线**：默认开。
- **显示底部进度条**：默认开。
- **水平镜像**：默认关，适合搭配分光镜提词器使用。

**收起条**

- **在收起条显示提词器进度**：默认关。
- **收起条样式**：仅进度（默认）/ 图标 + 进度 / 标题 + 进度。

**语音跟读**

- 当前版本支持手动滚动与按速自动滚动。语音识别跟读将在插件平台开放语音识别服务后补齐。

## 开销和数据来源

- 不联网，不申请麦克风权限，不读取其他插件或应用数据。
- 设置保存在插件数据目录的 `config.json`（随浮屿设置备份与跨设备同步），讲稿保存在本地 `scripts.json`。
- 仅在展开提词器页并处于播放状态时按屏幕刷新率推进滚动，暂停或收起岛后无后台轮询开销。

---

## English

`@fuyu/teleprompter` · Official Fuyu plugin · Windows / macOS

Scrolls your speaking script smoothly right below the notch so you can keep eye contact while presenting or recording.

### Where it shows up

- **Island page**: adds a "Teleprompter" page below the notch with quick play/pause, restart, speed, and font size controls.
- **Collapsed bar** (off by default): when enabled in settings, shows current script progress and opens the Teleprompter page on click.
- **Its own window**: click "Open in its own window" at the top right of the Teleprompter page and the script scrolls in a small always-on-top window you can drag next to your camera and resize. The island page becomes a remote for play and speed; "Bring it back to the island" closes the window.
- **Settings → Plugins → Teleprompter**: manage multiple scripts and every scrolling, display, and collapsed bar option.

### How to use it

1. Fresh installs include two sample scripts so you can test scrolling immediately. Create, edit, reorder, or switch scripts in settings.
2. Click Play to start smooth auto-scrolling, Pause to stop at any time, and Restart to jump back to the top.
3. Scroll manually with your mouse wheel or trackpad at any time, or click the thin bottom progress bar to jump to any point in the script.
4. Hovering the script area pauses scrolling automatically while you improvise, then resumes when you move away. When focused, press Space to play/pause, ↑ / ↓ to nudge, [ / ] to adjust speed, - / + to resize text, and R to restart.
5. Optionally bind shortcuts in Settings → Shortcuts for opening Teleprompter, opening it in its own window, toggling play/pause, and restarting.

### Settings

**Scripts**

- Script list: create, edit, delete, reorder, and click any script to make it active, with word count and the estimated time it takes to scroll through ("No scrolling" when it fits on screen). Up to 50 scripts, 20,000 characters each.

**Scrolling**

- **Scroll speed**: 12–120 px/s (default 32 px/s), with Slow / Normal / Fast / Rapid presets and a fine slider.
- **Start countdown**: None (default), 3s, or 5s.
- **Pause automatically while hovering the script**: on by default.
- **Loop back to the start after reaching the end**: off by default.

**Display**

- **Font size**: 14 / 16 (default) / 18 / 20 / 22 px (adjustable 13–24 px on the island).
- **Line spacing**: Compact / Normal (default) / Relaxed.
- **Visible lines**: 3 / 4 (default) / 5 / 6 lines.
- **Alignment**: Center (default) / Left.
- **Show reading guide line**: on by default.
- **Show bottom progress bar**: on by default.
- **Mirror horizontally**: off by default, for beam-splitter teleprompter rigs.

**Collapsed bar**

- **Show Teleprompter progress on the collapsed bar**: off by default.
- **Bar style**: Progress only (default), Icon + progress, or Title + progress.

**Voice follow**

- Manual and timed auto-scrolling are supported in this release. Speech-following scroll will be added once the plugin platform exposes a voice recognition service.

### Cost and data

- No network access, no microphone permission, and no access to other apps' data.
- Settings are saved in `config.json` (included in Fuyu settings backup and sync), and scripts are stored locally in `scripts.json`.
- Scrolling runs only while the Teleprompter page is visible and playing, with zero background polling when paused or collapsed.

---

## 给开发者 · For developers

- 插槽：`island.page/v1`、`island.collapsed/v1`、`settings.section/v1`；可选能力：`island`、`settings`、`locale`；命令：`open`、`toggle`、`reset`。
- 在本目录 `pnpm build` 构建、`pnpm dev` 调试；写插件看[插件文档](https://github.com/TixXin/fuyu/blob/main/docs/plugins/README.md)。
