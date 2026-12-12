# WebView2 GPU 进程内存拆解（2026-12-11）

目标：搞清 Windows 上 GPU 进程为什么占 300 MB 以上。结论先写：**大头不是 CSS，是可见窗口的合成表面；设置窗口一开就多 144 MB。** 这一轮没有改代码，只定位和排除。

## 实测（winrel，0.3.17 正式安装版，GPU 进程 `--user-data-dir=...com.tixxin.fuyu\EBWebView`）

同一进程、同一台机器，在设置窗口开着时关掉它，再采样（`Get-Process` 私有内存 + `\GPU Process Memory(pid_*)\Dedicated Usage`）：

| 状态 | GPU 私有内存 | GPU 专用显存 |
|---|---|---|
| 主岛 + 设置窗口（1270×1052 物理像素）+ 桌面小组件画布（3072×1680，铺满显示器） | 328 MB | 313 MB |
| 关掉设置窗口后 25 秒 | 190 MB | 170 MB |
| 关掉设置窗口后 60 秒 | 184 MB | 170 MB |

- 设置窗口单独贡献约 **144 MB**，关掉后立刻回落、不用等空闲销毁。这和 `docs/research/platform/memory-and-performance.md` 里「看插件监控页本身会让 GPU 变大」一致，数字现在有了：约 140 MB，不是「约 100 MB」整体。
- 关设置后剩下的 185 MB 是主岛（828×460）+ 隐藏的剪贴板预热窗口 + 桌面小组件画布（可见、3072×1680，透明）+ 浏览器侧固定开销。专用显存 170 MB 说明是真实的显存纹理，不是 CPU 侧堆。
- 对照：同机别的应用的 WebView2 GPU 进程分别是 109 MB 和 73 MB，所以固定底噪约 70–110 MB，浮屿自己多出的约 80–110 MB。
- 对窗口发 `WM_CLOSE` 没法隐藏桌面小组件画布（它挂在桌面层，`CloseRequested` 之外的路径），所以「关掉小组件」这一档没量到；需要在设置里关小组件再采样。

## 已排除

- **`backdrop-filter`**：源码里 53 处里，主岛舞台上的玻璃模糊在 `IslandGlass.css` 已经对 `#root > main.stage` 和 `--glass-active` 关掉（`backdrop-filter: none`），其余多在设置页、弹窗、托盘卡片和一次性提示里，要么页面不开就不挂载，要么面积很小。收起闲置时主岛上没有大面积常驻的 `backdrop-filter`，所以去掉模糊换不到几十 MB。
- **常驻 `will-change`**：7 处，都是 `opacity` 且元素很小，每层约几 KB 到几百 KB，可忽略。
- **桌面小组件画布隐藏时**：`desktop_widgets/runtime.rs` 已经做了被遮挡时挂起、关功能时 `destroy`，不是漏掉空闲回收。

## 还没量、下一步

1. 关设置、关桌面小组件、只剩主岛，采一次「收起闲置」基线，把 185 MB 拆成「画布」和「其余」。桌面小组件开启状态存在 WebView 的 localStorage 里，没有文件开关，要在设置界面里点。
2. 开侧边翼、开截图各采一次（侧边翼窗口是否按边缘全高创建要看 `side_dock/mod.rs` `dock_window_rect`）。
3. 如果画布占大头：候选是桌面小组件画布不铺满显示器，改成只覆盖有小组件的矩形（要改 `desktop_widgets` 的命中和坐标，观感不变但改动不小，先问用户）。
4. 设置窗口：打开期间的 GPU 额外占用 144 MB，可看 DevTools Layers 里是哪个页面（外观 / 主题页的 `StickyIslandPreview`、`IslandPreview` 带 `backdrop-filter`）撑起来的；关窗即还，不影响常驻。

## 做法备忘

- 从 ssh 里 `EnumWindows` 看不到会话 1 的窗口，要用计划任务（`Register-ScheduledTask -Principal Interactive`）进会话 1 跑，结果写临时文件再读。
