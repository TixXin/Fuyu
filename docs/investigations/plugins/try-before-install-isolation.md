# 先试再装的隔离验证（E77.8.3）

> 日期：2026-12-03。问题：在浮屿设置窗口里用 `sandbox="allow-scripts"`（不给 `allow-same-origin`）的 iframe 跑插件的试用页，框架里的脚本碰得到什么。结论写进 [plugin-bundles-and-try-before-install.md](../../research/plugin/plugin-bundles-and-try-before-install.md)「二、先试再装」。任务 [E77.8.3](../../tasks/0-archive/E/E77.8.3.md)，属于 [E88.1](../../tasks/0-archive/E/E88.1.md)。

## 环境和做法

| | Windows | macOS |
|---|---|---|
| 机器 | tixxin-computer，Windows 11 26300，WebView2 158.0.4370.45 | tixxindeair，macOS 27.2（26B123），WebKit 22625.2.8 |
| 构建 | `e9ce50891` 的 lane-37 开发版（`tauri build --debug`），和正式版并存 | 主工作区（`455533b7b` 加当时未提交的改动）的 lane-37 开发版 `.app` |

- **探针插件**：一个开发插件（`source: dev`），设置窗口客户端在页面里造出几种沙箱框架，框架里的探针脚本逐项试，结果用 `postMessage` 交回父页面，再经插件宿主写成文件。框架种类：`srcdoc` 内联脚本、`srcdoc` 外链脚本、`blob:` 页面（内联加外链）、`data:` 页面（内联加外链）、直接把 `fuyu-plugin` 地址当框架地址，另有一个忙等 3 秒的框架，父页面同时每 50 ms 记一次计时器间隔。外链脚本放在插件的 `dist/` 下（协议只放行插件登记过的客户端文件所在目录，放在插件根目录会 404）。
- **Windows 另用 CDP 复核**：开发版带 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=…` 启动，经 SSH 转发后用 `Target.setAutoAttach` 附到每个框架，在框架的上下文里直接执行探针（等于任务清单里「控制台切到框架里执行」）。这样连脚本本来跑不起来的框架也测到了。
- Mac 的 debug 构建关掉了右键菜单，Safari 的 Web Inspector 又不能自动点，所以 Mac 只有探针插件这一种测法：结果只覆盖脚本真能跑起来的框架。

## 结果

| 试的项 | Windows（WebView2） | macOS（WKWebView） |
|---|---|---|
| 框架里的内联脚本 | 不跑：`srcdoc`、`blob:`、`data:` 都继承应用的 CSP，`script-src` 没有 `'unsafe-inline'` | 同左 |
| 外链 `fuyu-plugin` 脚本 | `data:`、`blob:` 框架能跑；`srcdoc` 框架去取 `http://fuyu-plugin.localhost/…` 报 `ERR_CONNECTION_REFUSED` | `srcdoc`、`data:`、`blob:` 都能跑 |
| 把 `fuyu-plugin` 地址当网页开 | 不行：协议对 `.html` 回 `application/octet-stream` 加 `nosniff`，自带 CSP `default-src 'none'` | 同左 |
| 来源 | `null` | `null` |
| `window.__TAURI_INTERNALS__` | **有**（还有 `window.ipc`、`chrome.webview`）：Tauri 把初始化脚本标成只注入主框架，wry 在 WebView2 上没实现这个开关 | 没有（只注入主框架）；有 `webkit.messageHandlers.ipc` |
| 调 Tauri 命令 | 不行：`invoke` 被拒「Origin header is not a valid URL」；框架里把 `fetch` 换成必失败的函数，逼 IPC 走 `postMessage` 备用通道（带着 invoke key），命令也不执行。对照：主页面走同一条备用通道能打开设置窗口 | 不行：没有 `invoke`；直接 `fetch ipc://localhost/…` 回 500；`webkit.messageHandlers.ipc.postMessage` 能发出去，但没有 invoke key，造不出能执行的消息 |
| 插件宿主的 WebSocket | 连不上 | 连不上 |
| 本机接口 `/v1/health` | 连不上 | 连不上 |
| 父页面 DOM、`parent.__TAURI_INTERNALS__`、`top.location` | 跨源被拦 | 跨源被拦 |
| `localStorage`、`sessionStorage`、IndexedDB、cookie | 都被拦 | 都被拦（cookie 读出空串） |
| `fuyu-plugin` 上的 `plugins.yml` | 404 或取不到 | 404 |
| 联网：`fetch https://example.com`（no-cors） | **能**（继承了应用 CSP 的 `connect-src https: http:`） | **能** |
| 外网图片 | **能**（继承 `img-src https: http:`） | **能** |
| WebRTC | 能建 offer，候选地址是 mDNS 混淆过的 `.local`，没有真实 IP | 能建 offer，没有候选地址 |
| `window.open` | 返回 `null` | 返回 `null` |
| 表单提交、顶层跳转、`alert` | 表单不提交，顶层跳转报权限错误，`alert` 被忽略 | 同左（顶层跳转报 The operation is insecure） |
| 框架里死循环（忙等 3 秒） | 设置窗口不卡：框架在单独进程，父页面计时器最大间隔 56 ms | **设置窗口卡住**：框架和父页面同一线程，父页面计时器最大间隔 3024 ms |

## 结论

- **碰不到浮屿**：两个系统上，沙箱框架里的脚本都调不到 Tauri 命令，连不上插件宿主和本机接口，读不到父页面和任何存储。按 E77.8.3 定的规则，先试再装照方案 (b) 做（先官方、作者选择加入）。
- **但现在的写法跑不起来，也挡不住联网**：试用页不能用 `srcdoc` 内联（两边都被 CSP 拦），Windows 上 `srcdoc` 连外链脚本都取不到；`srcdoc`、`blob:`、`data:` 都继承应用那条允许 `https:` 的 CSP，试用页能往外发请求。
- **Mac 上死循环会卡住设置窗口**。

实现时要做的（建的实现任务见研究文档）：

1. 试用包做成「网页加脚本文件」，由 `fuyu-plugin` 协议开一个专门的试用路由给沙箱框架用：这个路由回 `text/html`，带自己的 CSP（`default-src 'none'`，脚本和样式只放试用包所在目录，`img-src` 只放 `data:` 和包内，`connect-src 'none'`），回应头加 `sandbox` 指令做第二道保险。框架用这个地址打开，不用 `srcdoc`、`blob:`、`data:`。这要改 `src/desktop/tauri/src/plugin_kernel/protocol.rs`，属于内核线（E88.3）。
2. 父页面只收尺寸这类无害消息，校验 `event.source` 是那个框架、`event.origin` 是 `"null"`。
3. Mac 上试用页卡住设置窗口的问题：试用放进单独的窗口（独立的 webview），或者只对官方插件开放并接受这个风险。E77.8.4 先只对官方开放；E77.8.5（2026-12-04）放进了单独的试用窗口，Mac 实测死循环时设置页计时器最大间隔 53–56 ms，结果见研究文档「风险」的「卡死」。
4. Windows 框架里有 `__TAURI_INTERNALS__`（含 invoke key 的闭包），现在靠 Tauri 的来源检查和「子框架的 postMessage 不处理」挡住。升级 Tauri、wry 之后要重跑这份验证。
