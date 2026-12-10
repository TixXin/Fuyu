# 其他应用的通知上岛

浮屿可以把任意应用发的 Windows 系统通知搬到岛上（C57，#1349）：用户在设置里勾选应用，这些应用来通知时岛上弹横幅，显示应用图标、标题和正文摘要，点「打开」切到那个应用。QQ、微信和「更多聊天软件」里的 7 款应用照旧走各自的消息来源，不受影响。

## 开启与设置

1. 打开「设置 → 消息 → 来源」，找到「其他应用的通知」分组，打开「在岛上显示」。**默认关闭**，新安装和旧版升级都一样。
2. 打开时浮屿请求 Windows 的「通知访问」权限。没授予时分组里显示「授权」按钮；被拒绝过的显示「去设置」，打开 Windows 设置的通知隐私页。
3. 下面列出浮屿启动以来发过通知的应用（最多 100 个，最近的在前），每个一行开关，勾上就上岛，不用手填应用 ID（AUMID）。勾过但这次启动后还没发过通知的应用也留在列表里，标「这次启动后还没发过通知」。最多勾 50 个。
4. 已经由专门来源接管的应用（例如开了「飞书」来源时的飞书）标「已由「飞书」来源提醒，这里不重复弹」。
5. macOS：开关灰掉，说明写 macOS 没有让别的应用读取通知的系统接口、暂不支持。原因见 [macos-notification-mirroring.md](../research/macos/macos-notification-mirroring.md)。

## 怎么实现

- 内置插件 `app-notices`（`src/desktop/ui/features/builtins.json`，`defaultOff: true`），后台程序 `listener`。前端在 `src/desktop/ui/features/app-notices/`，后端在 `src/desktop/tauri/src/app_notices/`。
- 后端订阅共用的 Toast 监听中心 `src/desktop/tauri/src/toast_notifications/`（和 QQ、7 款聊天软件共用一个 `UserNotificationListener` 轮询线程），按勾选应用的 AUMID 精确匹配。
- 开启或改勾选后，第一次轮询只记下通知中心里已有的通知，不弹；之后新出现的才弹，每次轮询最多 5 条。和另一个浮屿实例共存、本实例让位时不弹（`coexist::banner_visible`）。
- 横幅走 `island-notices/v1` 窗口服务（`pluginId: "app-notices"`），带一个「打开」按钮，动作 ID 是 `open:<AUMID>`。打开应用：AUMID 带 `!` 的打包应用用 `IApplicationActivationManager` 激活，其他的用 `explorer.exe shell:AppsFolder\<AUMID>`。只能打开出现在最近列表或已勾选里的应用。
- 图标用 `AppInfo.GetFromAppUserModelId(...).DisplayInfo.GetLogo(64×64)` 读成 data URL，按应用缓存在内存里；读不到就不带图标。

## 隐私

- **不落盘、不留历史**：通知内容只在内存里转一次就交给岛上横幅，不写文件，不进消息页列表，横幅消失就没了。
- 最近发过通知的应用列表只在内存里，退出就清空。
- 落盘的只有勾选的应用 ID 和名称，存在内置插件配置 `plugins-v3/plugins.yml` 的 `app-notices.config.apps`（JSON 字符串）。
- 标题最多 120 字、正文最多 300 字，超出截断。

## 命令与事件

| 名称 | 说明 |
|---|---|
| `get_app_notices_state` | 返回 `{ status, error, apps }`，`status` 是 `disabled` / `waiting` / `listening` / `permissionDenied` / `permissionRequired` / `error`，`apps` 每项 `{ id, name, coveredBy }` |
| `request_app_notices_access` | 请求通知访问权限 |
| `open_app_notices_settings` | 打开 Windows 通知设置，参数 `access` 为真时打开隐私页 |
| `open_notice_app` | 按 AUMID 打开应用 |
| `app-notices-arrived` | 发给 `main` 窗口，载荷是一条通知 `{ id, appId, appName, title, body, createdAt, icon }` |
| `app-notices-changed` | 发给 `settings` 窗口，载荷同 `get_app_notices_state`，状态变了才发 |

非 Windows 上命令都返回「不支持」错误。

## 以后

- 进消息页：现在只弹横幅。要在消息页留列表、按应用分组，接 `messages/v1` 服务另开任务。
- macOS：见调研文档里「以后要做的前提」。
