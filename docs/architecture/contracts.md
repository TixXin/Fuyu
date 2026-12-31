---
status: active
last_reviewed: 2026-12-08
---

# 对外契约清单

> 本文只讲正式版 Fuyu（`src/desktop/`）。纯 Rust 新版 Fuyu Next 的契约是代码：插件服务在 `src/fuyu/sdk/contracts/` 和 `src/fuyu/sdk/system/`，标识、更新地址和文件关联在[打包说明](../../src/fuyu/app/packaging/README.md)。

纯重构中下列标识不得改变，规则见根目录 [AGENTS.md](../../AGENTS.md#对外契约不得随意变更)。这份只是索引，内容按主题分在 [contracts/](contracts/) 下，用到哪份读哪份；新增契约时写进对应的分册，都不合适就新建一份并在下面加一行。

找某个标识或条目：`grep -rn '<标识或条目名>' docs/architecture/contracts/`。别处写的「contracts.md 某节」按下面的节和表找文件。条目里的「见上表」「见上面」「见下面」指向的内容不在本分册时，同样按名字搜。

## localStorage key

全部 `fuyu-*` key 的数据格式和定义位置：[contracts/storage-keys.md](contracts/storage-keys.md)。

## 事件

Tauri 事件的载荷、发送方和目标：[contracts/events.md](contracts/events.md)。

## 其他

| 分册 | 装什么 | 别处按名字引用的条目 |
|---|---|---|
| [contracts/app-system.md](contracts/app-system.md) | 应用标识、窗口 label、Tauri 命令与错误、托盘、快捷键、系统权限、开机自启、更新、新手引导、后台内核与设置保存、岛关着时的入口 | 「窗口 label：」「插件市场的试用窗口」「仓库改名」 |
| [contracts/island.md](contracts/island.md) | 岛的形态与位置、外观和动效、尺寸、页面与组件、刘海和任务栏 | |
| [contracts/clipboard-media.md](contracts/clipboard-media.md) | 剪贴板、链接书签、截图、录屏、语音输入、歌词缓存 | |
| [contracts/agent.md](contracts/agent.md) | AI Agent 的钩子、各家会话、SSH 远程、回复状态标记、岛上审批与提问、通知和花费 | |
| [contracts/data-sync.md](contracts/data-sync.md) | 待办、日历、提醒和计时的触发、跨设备同步、局域网直连、配置包 | 「待办的同步时间」「跨设备同步引擎」「市场插件的名单」「配置包 `.fuyu-profile` 与命令行」 |
| [contracts/local-api-mobile.md](contracts/local-api-mobile.md) | 本机接口、`fuyu` 命令与 MCP、实时活动、手机线协议和本机存储 | |
| [contracts/plugins.md](contracts/plugins.md) | 第 3 版宿主、插件服务与插槽、授权、密值、深链；「插件」（第 2 版，已删除）的旧契约 | 「插件」 |
| [contracts/plugin-market.md](contracts/plugin-market.md) | 插件包、市场目录与下载、团队源、套装、第 2 版市场和迁移 | 「插件改名」「市场图片走本地缓存」「插件错误反馈」 |
| [contracts/builtin-plugins.md](contracts/builtin-plugins.md) | 内置插件的开关表、配置和逐个迁移、各内置插件自己的命令和设置 | 「内置插件的开关表」「`plugins.yml` 坏了时，内置插件的开关」「内置插件的配置」「内置插件迁移，消息」「消息页布局」 |
| [contracts/ai-search-actions.md](contracts/ai-search-actions.md) | AI 问答与服务提供者、划词动作条、统一搜索、动作 | 「动作的分享」「AI 问答地基」（C191.1） |

总览见 [overview.md](overview.md)。

## 改名兼容（D17）

旧名（FocuSD / fly-island）兼容代码的清单和删除时间：[contracts/renames.md](contracts/renames.md)。到期前不删。
