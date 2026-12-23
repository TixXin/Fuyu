# 更新记录 · Changelog

## 1.1.4

- 修复：文件一时读不出或损坏时，你的讲稿会在下次保存时丢掉；现在读不出就不写，坏了会留底，有备份就从备份恢复。
- 「加载示例讲稿」和「恢复示例讲稿」不会再盖掉刚读回来的内容。
- 讲稿没存上时，编辑框会留着你写的内容，不再直接关掉。

- Fixed: your scripts could be lost on the next save when the file couldn't be read or was damaged. An unreadable file is now left alone, and a damaged one is kept aside and restored from the backup if there is one.
- “Load sample scripts” and “Restore samples” no longer replace what was just read back.
- When a script can't be saved, the editor keeps what you wrote instead of closing.

## 1.1.3

- 修复：Mac 上正在用别的应用时，鼠标移到提词器的独立窗口上，讲稿不会按「鼠标悬停时自动暂停」停下，要先点一下窗口。现在移上去就暂停，移开继续；这时停在窗口里任何位置都算（需要会报告鼠标进出窗口的浮屿版本，旧版本里照旧）。

- Fixed: on a Mac, with another app in front, moving the pointer over the teleprompter's own window did not pause the script although "Pause automatically while hovering the script" was on; the window had to be clicked first. It now pauses under the pointer and carries on afterwards, anywhere in the window in this case (needs a Fuyu version that reports the pointer entering and leaving a window; older versions behave as before).

## 1.1.2

- 预计时长改为实际滚完要多久：岛上按讲稿真实高度和速度算，设置里按字号、行距和速度估。以前按朗读字数算，和实际能差好几倍。短到一屏放得下的讲稿写「不用滚动」。
- 修复：讲稿在独立窗口里滚动时，如果插件在后台重新启动，窗口留着但讲稿跳回开头并停住，岛上那一页还显示「在独立窗口打开」。现在从原来的位置接着滚，不重新倒数；岛上那一页显示「收回到岛上」（这一项需要会报告窗口恢复的浮屿版本，旧版本里照旧）。

- The estimated duration now tells how long the script takes to scroll: measured from the real script height on the island, and estimated from text size, spacing and speed in settings. It used to count words as if read aloud and could be off several times over. A script short enough to fit on screen says "No scrolling".
- Fixed: when the plugin restarted in the background while the script was scrolling in its own window, the window stayed but the script jumped back to the start and stopped, and the island page offered "Open in its own window" again. The script now carries on from where it was, without a new countdown, and the island page shows "Bring it back to the island" (this last part needs a Fuyu version that reports restored windows; older versions behave as before).

## 1.1.1

- 保存讲稿与设置时改为经临时文件原子替换写入；写入失败时回滚内存变更并将错误返回给界面展示，不再静默吞掉错误。

- Write `config.json` and `scripts.json` atomically via temporary files, rolling back in-memory mutations and surfacing errors to the UI instead of silently swallowing write failures.

## 1.1.0

- 提词器可以在独立窗口里滚动（插槽 `plugin-window.view/v1`）：提词器页右上角点「在独立窗口打开」，或用新命令「提词器：在独立窗口打开」，讲稿移到置顶小窗口，能拖动、缩放；岛上那一页变成遥控器，点「收回到岛上」关掉窗口。需要浮屿 0.3.16-beta.2 或更新。

- The script can scroll in its own window (slot `plugin-window.view/v1`): click "Open in its own window" on the Teleprompter page, or run the new command "Teleprompter: Open in its own window", and the script moves to a small always-on-top window you can drag and resize. The island page becomes a remote; "Bring it back to the island" closes the window. Needs Fuyu 0.3.16-beta.2 or later.

## 1.0.1

- 适配展开面板统一布局与无滚动条规范：页面撑满面板高度、固定顶栏并由主内容区自适应剩余空间，不再写死列表高度、不再出现双重滚动或原生滚动条。

- Adopted the unified island panel layout and no-scrollbar design spec: the page fills the panel height with a pinned header and a flexible scroll area, eliminating hardcoded list max-heights, double scrollbars, and visible native scrollbars.

## 1.0.0

- 首个版本：在刘海下方平稳显示并滚动讲稿，支持多份讲稿管理、手动滚轮/键盘滚动、按速自动滚动、播放/暂停、调速、调字号、阅读焦点线、悬停自动暂停、开始前倒数、循环滚动、水平镜像与可选收起条进度显示。
- 注：当前版本提供手动与自动滚动；语音识别跟读待插件平台公开语音识别服务后补齐。

- First release: scrolls speaking scripts smoothly right below the notch, with multi-script management, manual wheel/keyboard scrolling, timed auto-scroll, play/pause, speed and font size controls, reading guide line, pause on hover, optional start countdown, looping, horizontal mirror, and optional collapsed bar progress.
- Note: manual and timed auto-scrolling are included in this release; speech-following scroll will follow once the plugin platform exposes a voice recognition service.
