# 把第 3 版插件搬到新版

先在空目录按[入门页](README.md)建一个计数器。想保留 TypeScript 和纯 JS 依赖就选 Node。当前 Node 模板与桌面宿主的入口还没接上，先用模拟宿主核对行为。选 Rust 时可以沿用数据格式，再把逻辑改写成 Rust。两种路线都要重新声明界面。旧包和新包扩展名都叫 `.fuyu`，直接改名或只补 `runtime` 都不能完成迁移。

## 先搬清单

对照[旧版天气清单](https://github.com/TixXin/fuyu/blob/main/docs/plugins/package.md#L9-L42)、[新版 Node 清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/package.json#L1-L23)和 [Rust 清单](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/metadata.toml.tmpl#L1-L10)。只把需要的字段搬到新模板。

| 第 3 版 | 新版写法 |
|---|---|
| `package.json.name` | 保留自己的 `@作者/名字`。Node 仍用 `name`，显式写 `fuyu.id` 时要一致。Rust 用短名做包名，完整 id 写进 `package.metadata.fuyu.id` |
| `fuyu.manifest`、`host`、`client` | Node 顶层写 `"type": "module"`、`"main": "src/index.ts"`，在 `fuyu` 里写 `"runtime": "node"`。Rust 用 `cdylib`，`runtime = "rust"`。最终包都读 `plugin.toml` |
| `version`、`license`、`repository` | Node 放包顶层，Rust 放 `[package]`。市场仓库地址用完整 GitHub HTTPS 地址 |
| `displayName`、`description`、`zh-CN` | 改为 `title`、`summary`、`zh`，保留 `en`。按钮等文案分到 `text/zh.toml`、`text/en.toml` |
| `platforms`、`engines.fuyu` | 系统列表改 `systems`，值为 `windows`、`macos`。市场条目的最低版本是 `minFuyu`，别把旧版 npm 范围原样填入 |
| `screenshots` 的路径和说明对象 | [Node 工具](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/node.rs#L149-L159)读图片路径数组，资源放 `assets/` |
| `inject.required`、`inject.optional` | 改为 `uses`，逐个核对新服务名、参数和返回值。`provides` 写自己提供的契约。处理提供者没装或停用的情况 |
| `slots`、`config` | 改成 `points` 和 `settings` 数组，设置见[设置页](settings.md) |
| `commands[].keybinding`、`when.app`、菜单 | [命令](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/manifest.rs#L37-L65)用 `key`、`mac_key`、`only_in`。托盘菜单用 `in_tray`。打开岛页用 `opens_island` 和 `view` |
| `fileHandlers` | 在命令的 `opens_files` 写带点的后缀。旧版交路径，新版[只交文件名和 UTF-8 正文](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/handed.rs#L161-L175)，[上限 64 KiB](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/handed.rs#L25)。链接用 `opens_links`。先展示给用户确认。[保留后缀](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/kernel/src/opening.rs#L18)不能拿来收自己的文件 |
| `permissions`、`network`、`isolation` | 新版不设插件权限表。别依赖旧字段来限制行为。系统授权仍由操作系统决定。Node 由[宿主管理工作线程](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/sandbox/src/node/host.mjs#L179-L201) |

## 再搬逻辑和界面

以[旧版喝水计数](https://github.com/TixXin/fuyu/blob/main/docs/plugins/first-plugin.md#L95-L116)为例。原来页面问宿主要杯数，点一下发 `drink`，宿主再通知页面。先只搬「点一次加一」。对照 [Rust 计数器](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/template/lib.rs.tmpl#L5-L38)和 [Node 计数器](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/examples/counter/src/index.ts#L1-L13)。

| 原来做的事 | Rust 插件 | Node 插件 |
|---|---|---|
| `apply(ctx)` 初始化 | 实现 `Plugin`，用 `start` 启动，`export!` 导出 | 默认导出 `definePlugin(...)`，用 `initial` 建初值，`start` 启动 |
| `ctx.host.call("count")` | `view` 读 `self.count` | `view` 读 `state.count` |
| 点击后调 `drink` | 按钮绑定 `Act::Add`，在 `act` 增加计数 | `view.button` 绑定 `'add'`，在 `act` 增加计数 |
| `ctx.clients.publish`、`ctx.host.on` 同步本页 | 用状态重画。异步结果交给 `cx.run` | 同样从状态画，`cx.run` 把 Promise 结果转成动作 |
| React、CSS、`ctx.slots.add` | `view` 返回 `fuyu_plugin::view` 节点 | `view` 返回 `@fuyu-app/plugin` 节点。去掉 JSX、DOM 和样式表依赖 |
| `ctx.locale`、配置变更 | `env.t`、`env.setting`、`settings_changed` | `env.text`、`env.settings`、`settingsChanged` |
| 注册命令 | 清单加 `commands`，在 [`command`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/templates/command/lib.rs.tmpl#L20-L24) 分支处理 | 清单同名，回调 [`command(state, command, cx)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/index.d.ts#L74-L87) |
| 订阅和清理 | `cx.watch`、`cx.unwatch`、`stop` | `cx.watch` 返回退订函数，交给 `cx.onDispose`，结束时处理 `stop` |
| `ctx.services.get` | `cx.service::<TimerV1>()` | `cx.service(TimerV1)` |

[旧服务列表](https://github.com/TixXin/fuyu/blob/main/docs/plugins/services-and-slots.md#L7-L30)里的名字要逐个查。`timers/v1` 现在用 `timer/v1`，审批查 `agents.approvals/v1`，截屏查 `screen/v1`。同名也要查方法。比如 `agents/v1` 现在用 `sessions`、`open`，用量另查 `agent-usage/v1`。两种调用方式见[服务表](services.md)。

## 最后搬每个插槽

对照[旧版插槽表](https://github.com/TixXin/fuyu/blob/main/docs/plugins/services-and-slots.md#L173-L198)和[新版接入点](points.md)。下面列的是迁移去向。旧属性不会自动转换。

| 旧插槽或接口 | 新版怎么做 |
|---|---|
| `island.page/v1`、`island.header/v1` | `island.page/v2`、`island.header/v2`。在 `view` 分开画 |
| `island.collapsed/v1` | `island.collapsed/v2`，用 `cx.trail` 送内容 |
| `island.collapsed-center/v1` | 居中字用 `Trail.center`。`island.center/v2` 没查到展示入口 |
| `island.alert/v1`、`island.notice/v1`、`island.overlay/v1`、`island.surface/v1` | 短提示用 `island.banner/v2`，悬停详情用 `island.hover/v2`。旧的优先级和强制展开参数不能照搬 |
| `island.line/v1`、`island.side/v1` | 岛下文字用 `island.line/v2`。竖向状态项没查到一一对应的入口 |
| `island.widget/v1`、`desktop.widget/v1` | 合用 `widget/v2`。大小重选 `s/m/l/w`。旧 `bar` 另做收起条 |
| `side-dock.action/v1` | `side-dock.action/v2`，声明命令 id |
| `tray-menu.card/v1` | `tray.card/v2`，用 `view` 画卡片 |
| `plugin-window.view/v1`、`ctx.windows` | `plugin-window/v1`，用命令或 `island/v1` 开关 |
| `settings.category/v1`、`settings.section/v1`、`settings.layout/v1` | 普通设置用 `settings` 和 `settings_groups`。没查到替换整个设置窗口的接口。自绘块接入状态见[设置页](settings.md) |
| `island.runner/v1`、`settings.runner/v1` | 监听搬到 `start`，清理放 `stop`。不要依赖某个窗口常驻 |
| `island.dev/v1`、`ctx.slots.define` | 当前[接入点列表](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/api/src/surface.rs#L23-L39)里没查到自定义插槽和调试条 |

## 旧数据和交付

1. 先让新插件在没有旧数据时能用。小状态按模板保存。数据文件放自己的目录，Rust 读 `env.data_dir()`，Node 读 `cx.env.dataDir`。别假设相同 id 会自动读到旧目录。
2. 需要导入时，先看 [`legacy/v1` 的只读约定](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/legacy/src/lib.rs#L1-L7)。用 `home` 找旧目录，按自己的旧格式读取，旧 SQLite 用只读方式打开。转换成功后才记录已导入。保留旧文件，导入失败可重试。
3. [`adopt_settings`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/legacy/src/lib.rs#L86-L93) 只填新插件声明过、类型匹配且用户未选过的值。没查到第三方的旧 `config` 整份自动迁移。
4. 先核对旧版的加一、重启恢复、语言切换和停用行为。再用 `fuyu plugin check`、`dev`、`build` 走[打包和文件安装](publish.md)。不要沿用旧市场投稿脚本。
