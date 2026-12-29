# 想做什么，就查哪项服务

下面按任务列出 SDK 契约。Node 一列是开发包的调用写法。桌面端目前不能直接加载 Node 模板，先用[入门页](README.md)的模拟宿主看结果。

点服务名看 Rust 请求和返回值，点 Node 调用看 TypeScript 类型。每个服务只挑常用操作。要找同一服务的其他方法，先用 `fuyu plugin docs` 查名字，再用 `fuyu plugin docs timer/v1` 查签名和例子。遇到缺项，以表里的源码为准。

**先分清谁来回答。** 定时、文件等由[主程序注册](https://github.com/TixXin/fuyu/blob/main/src/fuyu/app/fuyu/src/engine.rs#L239-L303)。待办、歌词等需要相应的插件运行，例如[待办提供者](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/todos/src/lib.rs#L599)。有契约不保证本机有提供者。调用失败时保留原内容，告诉用户哪项没取到。浮屿不设插件权限表，操作系统仍可能要求授权。

## 第一次调用，读当前时间

1. 在 `[package.metadata.fuyu]` 或 `package.json` 的 `fuyu` 里填 `uses`，值是带版本的服务名数组。Rust 写 `uses = ["timer/v1"]`，Node 写 `"uses": ["timer/v1"]`。参考 [Rust 模板](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/templates/service/metadata.toml.tmpl#L1)。Node 打包会[补上能识别的静态调用](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/bundle.mjs#L60-L85)，动态选择的服务自己填。
2. Rust 加入提供契约的依赖。可以直接从 [`service` 模板](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/cli/src/new.rs#L131-L135)开始。按[模板的导入](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/templates/service/lib.rs.tmpl#L1-L5)，从 `fuyu_system_base::timer` 引入 `TimerV1` 和 `Now`，从 `fuyu_plugin` 引入 `Failure`，从 `fuyu_plugin::api` 引入 `Caller`。在 `start` 里取服务，把等待交给 `cx.run`。`Act::Received` 接收 `Result<Now, Failure>`。
3. Node 从 `@fuyu-app/plugin` 导入 `TimerV1`。在同步的 `start(state, cx)` 里把 Promise 交给 `cx.run`。下面的 TypeScript 片段适用于动作类型为 `string` 的插件，在 `act` 里接收字符串。

```rust
let timer = cx.service::<TimerV1>();
cx.run(async move { timer.now(Caller::default(), ()).await }, Act::Received);
```

```ts
const timer = cx.service(TimerV1)
cx.run(timer.methods.now(), t => String(t.unixMs), err => String(err))
```

Rust 对照[样例里的调用](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/world-clock/src/lib.rs#L403-L409)和[模板的结果处理](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/templates/service/lib.rs.tmpl#L28-L37)。若模板只传了 `Caller::default()`，补上第二个参数 `()`。Node 见[完整示例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/GUIDE.md#L48-L61)。Node 的 64 位数用 `bigint`，写入 JSON 状态前先转字符串。

## 怎么读表

- 表里是调用表达式。`req` 代表你按相应类型填好的请求。Rust 的 `caller` 用 `Caller::default()`。在同步回调里先取出服务，再像上面那样移进异步任务，别把借来的 `cx` 带进去。Node 调用返回 Promise，`.now()` 和 `.methods.now()` 都可用。
- 带 `out` 的调用分段返回。Rust 用 `let (out, parts) = fuyu_plugin::collect();`，调用成功后 `parts.take()`，数据多时用 [`each`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/plugin/src/parts.rs#L22-L42)。Node 提供 `onPart` 函数逐段消费，取消用 `signal`，见[网络样例](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/test/services.test.mjs#L19-L39)。
- 「未导出」表示当前 [Node 类型表](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L5)里没找到对应服务或方法。不要把 Rust 的名字直接拼成 JS 调用。要发岛上横幅，两边都能用 [`cx.banner`](points.md)，它和系统通知分开。

## 看时间、管窗口和提醒

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 读时刻和时区 | [`timer/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/base/src/timer.rs#L181) | `cx.service::<TimerV1>().now(caller, ()).await` | [`cx.service(TimerV1).now()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L145-L146) |
| 过一会儿提醒 | [`timer/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/base/src/timer.rs#L167) · `After` | `cx.service::<TimerV1>().after(caller, req).await` | [`cx.service(TimerV1).after(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L145-L146) |
| 打开插件设置 | [`island/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/island/src/protocol.rs#L13) · `Settings` | `cx.service::<IslandV1>().settings(caller, req).await` | [`cx.service(IslandV1).settings(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L81-L82) |
| 打开自己的窗口 | [`island/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/island/src/protocol.rs#L47) · `OpenWindow` | `cx.service::<IslandV1>().open_window(caller, req).await` | [`cx.service(IslandV1).open_window(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L81-L82) |
| 列出命令 | [`commands/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/plugins/src/commands.rs#L61) | `cx.service::<CommandsV1>().list(caller, ()).await` | [`cx.service(CommandsV1).list()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L125-L126) |
| 查看系统通知授权状态 | [`notify/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/integration/src/notify.rs#L168) | `cx.service::<NotifyV1>().access(caller, ()).await` | [`cx.service(NotifyV1).access()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L221-L222) |
| 发送系统通知 | [`notify/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/integration/src/notify.rs#L158) · `Post` | `cx.service::<NotifyV1>().show(caller, req).await` | 未导出 |
| 读系统外观 | [`appearance/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/integration/src/appearance.rs#L40) | `cx.service::<AppearanceV1>().current(caller, ()).await` | 未导出 |
| 查操作系统授权 | [`os-permission/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/desktop/src/permission.rs#L101) · `About` | `cx.service::<OsPermissionV1>().state(caller, req).await` | [`cx.service(OsPermissionV1).state(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L189-L190) |
| 打开文件或网址 | [`shell-integration/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/integration/src/shell.rs#L40) · `Open` | `cx.service::<ShellIntegrationV1>().open(caller, req).await` | [`cx.service(ShellIntegrationV1).open(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L225-L226) |
| 列出其他窗口 | [`windows/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/desktop/src/windows.rs#L73) | `cx.service::<WindowsV1>().list(caller, ()).await` | [`cx.service(WindowsV1).list()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L193-L194) |
| 看前台程序 | [`apps/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/desktop/src/apps.rs#L114) | `cx.service::<AppsV1>().front(caller, ()).await` | [`cx.service(AppsV1).front()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L185-L186) |
| 看焦点控件 | [`accessibility/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/desktop/src/accessibility.rs#L42) | `cx.service::<AccessibilityV1>().focused(caller, ()).await` | [`cx.service(AccessibilityV1).focused()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L181-L182) |

## 响应输入、处理剪贴板

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 查快捷键冲突 | [`hotkey/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/input/src/hotkey.rs#L110) · `Check` | `cx.service::<HotkeyV1>().conflicts(caller, req).await` | [`cx.service(HotkeyV1).conflicts(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L209-L210) |
| 读选中文字 | [`selection/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/input/src/selection.rs#L64) | `cx.service::<SelectionV1>().get(caller, ()).await` | [`cx.service(SelectionV1).get()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L217-L218) |
| 查粘贴目标 | [`paste/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/input/src/paste.rs#L49) | `cx.service::<PasteV1>().target(caller, ()).await` | [`cx.service(PasteV1).target()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L213-L214) |
| 看剪贴板格式 | [`clipboard/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/input/src/clipboard.rs#L255) | `cx.service::<ClipboardV1>().formats(caller, ()).await` | [`cx.service(ClipboardV1).formats()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L205-L206) |
| 读剪贴板 | [`clipboard/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/input/src/clipboard.rs#L251) · `Read` | `cx.service::<ClipboardV1>().read(caller, req).await` | [`cx.service(ClipboardV1).read(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L205-L206) |
| 写剪贴板 | [`clipboard/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/input/src/clipboard.rs#L253) · `Write` | `cx.service::<ClipboardV1>().write(caller, req).await` | [`cx.service(ClipboardV1).write(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L205-L206) |
| 查历史记录 | [`clipboard-history/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/clipboard/src/lib.rs#L255) · `List` | `cx.service::<HistoryV1>().list(caller, req).await` | [`cx.service(HistoryV1).list(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L69-L70) |
| 查常用语 | [`snippets/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/clipboard/src/snippets.rs#L114) · `Find` | `cx.service::<SnippetsV1>().phrases(caller, req).await` | [`cx.service(SnippetsV1).phrases(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L77-L78) |
| 看暂存的文件 | [`file-shelf/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/clipboard/src/shelf.rs#L69) | `cx.service::<FileShelfV1>().list(caller, ()).await` | [`cx.service(FileShelfV1).list()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L73-L74) |

## 存文件、读数据和搬旧设置

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 找常用目录 | [`fs/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/fs.rs#L278) | `cx.service::<FsV1>().known_dirs(caller, ()).await` | [`cx.service(FsV1).known_dirs()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L169-L170) |
| 读文件 | [`fs/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/fs.rs#L254) · `Read` | `cx.service::<FsV1>().read(caller, req).await` | [`cx.service(FsV1).read(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L169-L170) |
| 写文件 | [`fs/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/fs.rs#L256) · `Put` | `cx.service::<FsV1>().write(caller, req).await` | [`cx.service(FsV1).write(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L169-L170) |
| 分批扫描目录 | [`scan/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/scan.rs#L198) · `Tree` | `cx.service::<ScanV1>().tree(caller, req, out).await` | [`cx.service(ScanV1).tree(req, { onPart })`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L173-L174) |
| 压缩文件 | [`archive/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/archive.rs#L55) · `Create` | `cx.service::<ArchiveV1>().create(caller, req, out).await` | [`cx.service(ArchiveV1).create(req, { onPart })`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L161-L162) |
| 打开数据库 | [`db/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/db.rs#L233) · `Open` | `cx.service::<DbV1>().open(caller, req).await` | [`cx.service(DbV1).open(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L165-L166) |
| 分页查询 | [`db/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/db.rs#L241) · `Query` | `cx.service::<DbV1>().query(caller, req, out).await` | [`cx.service(DbV1).query(req, { onPart })`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L165-L166) |
| 查大块数据的大小 | [`blob/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/base/src/blob.rs#L111) · `Id` | `cx.service::<BlobV1>().size(caller, req).await` | [`cx.service(BlobV1).size(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L141-L142) |
| 取拼音 | [`text/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/data/src/text.rs#L48) · `Texts` | `cx.service::<TextV1>().pinyin(caller, req).await` | [`cx.service(TextV1).pinyin(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L177-L178) |
| 解码文字 | [`charset/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/charset.rs#L28) · `Vec<Text>` | `cx.service::<CharsetV1>().decode(caller, req).await` | [`cx.service(CharsetV1).decode(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L261-L262) |
| 创建密钥对 | [`crypto/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/machine/src/crypto/mod.rs#L248) | `cx.service::<CryptoV1>().make(caller, ()).await` | [`cx.service(CryptoV1).make()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L233-L234) |
| 列出本插件保存的条目 | [`secrets/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/machine/src/secrets.rs#L127) · `List` | `cx.service::<SecretsV1>().list(caller, req).await` | [`cx.service(SecretsV1).list(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L249-L250) |
| 查旧数据位置 | [`legacy/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/legacy/src/lib.rs#L73) | `cx.service::<LegacyV1>().home(caller, ()).await` | [`cx.service(LegacyV1).home()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L229-L230) |
| 列出备份 | [`backup/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/plugins/src/backup.rs#L56) | `cx.service::<BackupsV1>().list(caller, ()).await` | [`cx.service(BackupsV1).list()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L121-L122) |
| 提供同步数据说明 | [`sync.data/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/sync/src/data.rs#L102) · `Offer` | `cx.service::<SyncDataV1>().offer(caller, req).await` | [`cx.service(SyncDataV1).offer(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L137-L138) |

## 联网和连接其他设备

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 发网络请求 | [`net/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/net.rs#L229) · `Request` | `cx.service::<NetV1>().request(caller, req, out).await` | [`cx.service(NetV1).request(req, { onPart })`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L277-L278) |
| 下载到文件 | [`net/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/net.rs#L231) · `Download` | `cx.service::<NetV1>().download(caller, req, out).await` | 未导出 |
| 接收 HTTP 请求 | [`http-server/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/http_server.rs#L203) · `Listen` | `cx.service::<HttpServerV1>().listen(caller, req).await` | [`cx.service(HttpServerV1).listen(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L265-L266) |
| 在局域网广播 | [`lan/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/lan/mod.rs#L66) · `Announce` | `cx.service::<LanV1>().announce(caller, req).await` | [`cx.service(LanV1).announce(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L269-L270) |
| 列出连接 | [`links/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/links/mod.rs#L187) | `cx.service::<LinksV1>().list(caller, ()).await` | [`cx.service(LinksV1).list()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L273-L274) |
| 查端口监听者 | [`sockets/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/sockets.rs#L26) · `u16` | `cx.service::<SocketsV1>().listeners(caller, req).await` | [`cx.service(SocketsV1).listeners(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L281-L282) |
| 建立 TLS 连接 | [`tls/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/net/src/tls.rs#L179) · `Connect` | `cx.service::<TlsV1>().connect(caller, req).await` | [`cx.service(TlsV1).connect(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L285-L286) |
| 查转发程序 | [`relay/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/relay/src/lib.rs#L255) | `cx.service::<RelayV1>().program(caller, ()).await` | [`cx.service(RelayV1).program()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L289-L290) |

## 截图、处理图片、播放声音

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 列出显示器 | [`screen/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/capture/src/screen.rs#L174) | `cx.service::<ScreenV1>().displays(caller, ()).await` | [`cx.service(ScreenV1).displays()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L157-L158) |
| 截取画面 | [`screen/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/capture/src/screen.rs#L183) · `Capture` | `cx.service::<ScreenV1>().capture(caller, req).await` | [`cx.service(ScreenV1).capture(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L157-L158) |
| 打开选区 | [`screen-pick/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/capture/src/pick.rs#L316) · `Open` | `cx.service::<ScreenPickV1>().open(caller, req).await` | [`cx.service(ScreenPickV1).open(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L149-L150) |
| 请截图插件截图 | [`screenshots/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/capture/src/screenshots.rs#L51) · `Take` | `cx.service::<ScreenshotsV1>().take(caller, req).await` | [`cx.service(ScreenshotsV1).take(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L65-L66) |
| 登记截图操作 | [`screenshot.actions/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/capture/src/actions.rs#L219) · `Actions` | `cx.service::<ScreenshotActionsV1>().set(caller, req).await` | [`cx.service(ScreenshotActionsV1).set(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L57-L58) |
| 列出贴图窗口 | [`pin-window/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/capture/src/pin_window.rs#L232) | `cx.service::<PinWindowV1>().list(caller, ()).await` | [`cx.service(PinWindowV1).list()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L153-L154) |
| 请插件贴图 | [`pins/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/capture/src/pins.rs#L35) · `Pin` | `cx.service::<PinsV1>().pin(caller, req).await` | [`cx.service(PinsV1).pin(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L61-L62) |
| 生成缩略图 | [`image/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/image/src/image.rs#L345) · `Thumbnail` | `cx.service::<ImageV1>().thumbnail(caller, req).await` | [`cx.service(ImageV1).thumbnail(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L197-L198) |
| 识别文字 | [`ocr/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/image/src/ocr.rs#L98) · `Look` | `cx.service::<OcrV1>().recognize(caller, req).await` | [`cx.service(OcrV1).recognize(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L201-L202) |
| 查音量 | [`audio/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/sound/src/audio.rs#L145) | `cx.service::<AudioV1>().volume(caller, ()).await` | [`cx.service(AudioV1).volume()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L293-L294) |
| 列出系统媒体会话 | [`media-session/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/sound/src/media_session.rs#L215) | `cx.service::<MediaSessionV1>().sessions(caller, ()).await` | [`cx.service(MediaSessionV1).sessions()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L297-L298) |
| 查正在播放的内容 | [`media/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/media/src/media.rs#L150) | `cx.service::<MediaV1>().now(caller, ()).await` | [`cx.service(MediaV1).now()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L93-L94) |
| 查歌词 | [`lyrics/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/media/src/lyrics.rs#L78) · `Lookup` | `cx.service::<LyricsV1>().lookup(caller, req).await` | [`cx.service(LyricsV1).lookup(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L85-L86) |
| 登记歌词来源 | [`lyrics.source/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/media/src/lyrics_source.rs#L92) · `Put` | `cx.service::<LyricsSourceV1>().put(caller, req).await` | [`cx.service(LyricsSourceV1).put(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L89-L90) |

## 查看电脑状态和运行程序

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 查供电状态 | [`power/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/machine/src/power.rs#L63) | `cx.service::<PowerV1>().source(caller, ()).await` | [`cx.service(PowerV1).source()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L241-L242) |
| 查防休眠状态 | [`keep-awake/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/agents/src/keep_awake.rs#L51) | `cx.service::<KeepAwakeV1>().status(caller, ()).await` | [`cx.service(KeepAwakeV1).status()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L25-L26) |
| 查设备占用 | [`device/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/machine/src/device.rs#L55) | `cx.service::<DeviceV1>().in_use(caller, ()).await` | [`cx.service(DeviceV1).in_use()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L237-L238) |
| 看外接磁盘 | [`volumes/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/machine/src/volumes.rs#L38) | `cx.service::<VolumesV1>().external(caller, ()).await` | [`cx.service(VolumesV1).external()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L257-L258) |
| 读电池信息 | [`sysinfo/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/machine/src/sysinfo.rs#L230) | `cx.service::<SysinfoV1>().battery(caller, ()).await` | [`cx.service(SysinfoV1).battery()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L253-L254) |
| 找可执行文件 | [`process/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/system/machine/src/process.rs#L336) · `Which` | `cx.service::<ProcessV1>().which(caller, req).await` | [`cx.service(ProcessV1).which(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L245-L246) |

## 查找内容、安排日程

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 列出搜索来源 | [`search/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/search/src/search.rs#L105) | `cx.service::<SearchV1>().sources(caller, ()).await` | [`cx.service(SearchV1).sources()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L129-L130) |
| 注册搜索来源 | [`search.source/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/search/src/source.rs#L435) · `Source` | `cx.service::<SearchSourceV1>().register(caller, req).await` | [`cx.service(SearchSourceV1).register(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L133-L134) |
| 查最近消息 | [`messages/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/messages/src/lib.rs#L96) · `Which` | `cx.service::<MessagesV1>().recent(caller, req).await` | [`cx.service(MessagesV1).recent(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L97-L98) |
| 查待办 | [`todos/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/planner/src/todos.rs#L179) · `List` | `cx.service::<TodosV1>().list(caller, req).await` | [`cx.service(TodosV1).list(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L117-L118) |
| 读笔记 | [`notes/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/planner/src/notes.rs#L99) · `Ask` | `cx.service::<NotesV1>().get(caller, req).await` | [`cx.service(NotesV1).get(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L113-L114) |
| 查日程 | [`calendar/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/planner/src/calendar.rs#L112) · `Read` | `cx.service::<CalendarV1>().events(caller, req).await` | [`cx.service(CalendarV1).events(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L101-L102) |
| 查日历需要的时间范围 | [`calendar.source/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/planner/src/calendar_source.rs#L53) | `cx.service::<CalendarSourceV1>().window(caller, ()).await` | [`cx.service(CalendarSourceV1).window()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L105-L106) |
| 查节假日 | [`holidays/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/planner/src/holidays.rs#L56) · `Between` | `cx.service::<HolidaysV1>().days(caller, req).await` | [`cx.service(HolidaysV1).days(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L109-L110) |

## 翻译、提问和管理会话

| 想做什么 | 服务名 · Rust 请求类型 | Rust | Node |
|---|---|---|---|
| 翻译文字 | [`translator/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/ai/src/translator.rs#L118) · `Translate` | `cx.service::<TranslatorV1>().translate(caller, req).await` | [`cx.service(TranslatorV1).translate(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L49-L50) |
| 显示译文 | [`translation/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/ai/src/translation.rs#L31) · `Show` | `cx.service::<TranslationV1>().show(caller, req).await` | [`cx.service(TranslationV1).show(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L45-L46) |
| 登记翻译引擎 | [`translator.engines/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/ai/src/engines.rs#L120) · `Engine` | `cx.service::<TranslatorEnginesV1>().put(caller, req).await` | [`cx.service(TranslatorEnginesV1).put(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L41-L42) |
| 分段接收回答 | [`ai/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/ai/src/ai.rs#L154) · `Ask` | `cx.service::<AiV1>().ask(caller, req, out).await` | [`cx.service(AiV1).ask(req, { onPart })`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L33-L34) |
| 打开提问界面 | [`ask/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/ai/src/ask.rs#L25) · `Open` | `cx.service::<AskV1>().open(caller, req).await` | [`cx.service(AskV1).open(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L37-L38) |
| 列出会话 | [`agents/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/agents/src/agents.rs#L29) | `cx.service::<AgentsV1>().sessions(caller, ()).await` | [`cx.service(AgentsV1).sessions()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L5-L6) |
| 列出待确认事项 | [`agents.approvals/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/agents/src/approvals.rs#L191) | `cx.service::<ApprovalsV1>().list(caller, ()).await` | [`cx.service(ApprovalsV1).list()`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L9-L10) |
| 查会话支持的操作 | [`agents.control/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/agents/src/control.rs#L109) · `Key` | `cx.service::<ControlV1>().can(caller, req).await` | [`cx.service(ControlV1).can(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L13-L14) |
| 报送会话 | [`agents.harness/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/agents/src/harness.rs#L32) · `Vec<Session>` | `cx.service::<HarnessV1>().put(caller, req).await` | [`cx.service(HarnessV1).put(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L17-L18) |
| 分页读对话 | [`agents.transcript/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/agents/src/transcript.rs#L89) · `Ask` | `cx.service::<TranscriptV1>().page(caller, req).await` | [`cx.service(TranscriptV1).page(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L29-L30) |
| 查用量 | [`agent-usage/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/ai/src/usage.rs#L168) · `Ask` | `cx.service::<AgentUsageV1>().usage(caller, req).await` | [`cx.service(AgentUsageV1).usage(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L53-L54) |
| 跳到终端 | [`terminals/v1`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/contracts/agents/src/jump.rs#L178) · `Goto` | `cx.service::<TerminalsV1>().jump(caller, req).await` | [`cx.service(TerminalsV1).jump(req)`](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/generated/services.d.ts#L21-L22) |

## 想在变化时收到消息

| 操作 | Rust | Node |
|---|---|---|
| 监听时钟跳变 | `cx.watch(TimerV1::clock(), (), Act::Clock)` | `cx.watch(TimerV1.events.clock, null, t => String(t.unixMs))` |
| 取消监听 | 保存返回的 `watch`，调用 `cx.unwatch(watch)` | 保存返回的 `off`，调用 `off()`，或用 `cx.onDispose(off)` |
| 自己提供服务 | `cx.provide::<TodosV1>(Arc::new(server))` | `cx.provide(SelectionV1, implementation)` |
| 发布无筛选条件的事件 | `cx.publish(TodosV1::changed(), &changed)` | `cx.publish(TodosV1.events.changed, changed)` |

状态看 Node 的 `states`，事件看 `events`。先在 `provides` 写服务名，再在 `start` 注册实现。表中提供服务的两列各取一个样例，按自己实现的契约替换。见 [Rust 订阅与发布](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/plugin/src/cx.rs#L137-L187)、[待办变化](https://github.com/TixXin/fuyu/blob/main/src/fuyu/plugins/todos/src/upkeep.rs#L224)、[Node 提供者](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/test/services.test.mjs#L69-L89)和 [Node 订阅签名](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/node/service.d.ts#L62-L69)。
