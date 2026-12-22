# 更新记录 · Changelog

## 1.1.4

- 修复每天定时写入时恰好读不到待办，当天的摘要就再也不写的问题：现在会每 30 秒重试到写成为止；设置里的「读不到待办」也会自己恢复。
- 修复设置里定时写入的时间输入到一半被改回原值的问题。

- Fixed the daily digest being skipped for the whole day when the to-dos could not be read at that moment: it is now retried every 30 seconds until it is written, and the "could not read" message in settings clears by itself.
- Fixed the daily write time in settings snapping back while it was being typed.

## 1.1.3

- 修复在较旧版本浮屿上因打包了新版宿主导出而无法启动的问题，并按实际用到的接口与权限修正最低版本要求（>=0.3.11）。

- Fixed startup failures on older Fuyu versions caused by statically importing newer host service exports, and aligned engines.fuyu (>=0.3.11) with the interfaces and permissions actually required.

## 1.1.2

- 保存摘要设置时改为经临时文件原子替换写入 `todo-digest.json`；写入失败时不再静默吞掉错误或改动当前设置，并将原因返回给设置页展示。

- Write `todo-digest.json` atomically via a temporary file and surface settings write failures to the settings UI without mutating active settings instead of silently swallowing errors.

## 1.1.1

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.1.0

有了设置：可以每天定时写入，同一天再写会替换上一份，不再越叠越多。

- **同一天再次写入时替换上一份**（默认开）：原来每点一次就在笔记末尾多一份。现在替换今天上一份摘要；那一份被你在笔记里改过时，新的写在后面，你改的内容不动。
- **每天定时自动写入**（默认关，22:00）：到点时浮屿没开着，当天晚些时候启动后补写。
- 新设置：写入范围（只写未完成 / 未完成 + 已完成数 / 全部）、条目格式（列表 / 复选框 `- [ ]`）、全部完成时也写一句（默认开）、写完在岛上弹出提示（默认开）。改了马上生效。
- 设置里的预览直接显示将要写进笔记的内容，跟着设置变。
- 「写入摘要」命令接上了：在插件详情里点「运行」或给它设快捷键就能写。
- 过了零点自动换到新的一天；读不到待办时有中英文提示。
- 岛上的提示服务变成可选：没有它也照样写入，只是不弹提示。
- 写进笔记的文字和界面一样跟随界面语言。
- 名字统一成「待办摘要 / To-do digest」，说明改成一句话。
- 原来没有设置项，升级后全部取默认值。
- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 市场页补上截图：设置里的预览、全部设置项和写完后岛上的提示。
- 补了搜索关键词，在市场里搜「日报」「总结」「收工」也能找到。

Settings at last: write on a schedule, and writing again on the same day replaces the earlier digest instead of piling up.

- **Writing again on the same day replaces the earlier digest** (on by default): before, every click added another copy to the end of the note. If you edited the earlier digest in the note, the new one goes below it and your edits stay.
- **Write automatically every day** (off by default, 22:00). If Fuyu is not running at that time, it writes when it starts later the same day.
- New settings: what to write (open only, open + done count, or all), item style (list or `- [ ]` checkbox), a line when everything is done (on), and a notification on the island after writing (on). Changes apply right away.
- The preview in the settings shows exactly what will go into the note and follows the settings.
- The "Write to-do digest" command now works: run it from the plugin's details or give it a shortcut.
- It moves on to the new day after midnight, and says so in Chinese or English when it can't read your to-dos.
- Island notifications are now optional: without them the digest is still written, just without a notification.
- The text written into the note follows the interface language, like the settings.
- The name is now "To-do digest" everywhere and the description is one sentence.
- 1.0.0 had no settings, so everything starts at the defaults.
- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- The market page gets screenshots: the preview in the settings, all the settings, and the notice on the island after writing.
- Search keywords added, so "summary" or "journal" find it in the market.

## 1.0.0

首个版本。

First release.
