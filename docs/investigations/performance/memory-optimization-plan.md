# 浮屿内存全面优化方案（2026-12-11）

依据：[gpu-process-memory.md](gpu-process-memory.md)（winrel 实测）、[memory-long-run.md](memory-long-run.md)、[../../research/platform/memory-and-performance.md](../../research/platform/memory-and-performance.md)、[同类项目对比](../../research/platform/desktop-widget-memory-comparison.md)。本文只排「还剩什么、先做哪个、怎么验」，已做完的不重复。

## 现状（Windows，正式版）

| 进程 | 稳态 | 备注 |
|---|---|---|
| 渲染进程（主岛、剪贴板预热，开设置多一个） | 约 175 MB（2 个） | 页面本身的 JS 堆、DOM、位图 |
| GPU 进程 | 收起闲置约 185 MB；开设置约 330 MB；峰值曾到 840 MB | 实测专用显存占大头，是合成表面和纹理 |
| 插件宿主 node | 65–80 MB | 随已装插件涨 |
| WebView2 浏览器进程 | 约 40–50 MB | 固定 |
| `fuyu.exe` | 约 35–75 MB | 已不是大头 |

已做完不再碰：隐藏窗口 `IsVisible` 同步、空闲销毁、侧边翼降档、Segment Heap、emit 去重、去掉 mimalloc、插件宿主限堆。**Rust 侧优化已到头，剩下全在 WebView2。**

## 方案（按收益 / 代价排）

### A. 先补测量（不改代码，半天）

没有这一步后面的取舍都是猜。在 winrel 用 `scripts/perf/sample-memory.ps1`（正式安装版）：

1. 设置关、小组件关、只剩主岛收起：GPU / 渲染 / 总量 = 真基线。
2. 小组件开（说明画布成本）。
3. 设置开，逐页切（概览、外观、主题、插件、关于）各量一次 GPU：找出 144 MB 里哪一页最重。
4. 展开主岛、开侧边翼、开截图、开剪贴板弹窗各一次。
5. 连跑 8 小时看 GPU 峰值（840 MB 那种跳变）是否复现、什么操作触发。

> 采样要从会话 1 里跑（计划任务 `-LogonType Interactive`），ssh 里看不到桌面窗口。

### B. 桌面小组件画布缩成实际占用区域（最大的确定项，中等代价）

实测（winrel，对画布窗口 `ShowWindow(SW_HIDE)` 再恢复）：隐藏 30 秒后 GPU 私有内存 351→306 MB，恢复显示后 407 MB，有噪声但画布值约 40–70 MB。注意前端坐标系（`bounds.ts`、`layout.ts`、`arrange.ts`、壁纸背板、整屏编辑覆盖层）都假定窗口 = 工作区，缩窗口要同时改前端原点偏移，单独成任务，不和设置窗口治理混做。

现状：`desktop_widgets/runtime.rs` 每个显示器建一个整块工作区大小的透明窗口（winrel 上 3072×1680）。透明窗口走 DComp 合成，每个缓冲约 20 MB，还有 tile 和 swapchain。

- 做法 1（推荐）：画布窗口尺寸 = 所有小组件矩形的外包框，小组件增删拖动时调整窗口位置和大小（`set_rects` 已经把矩形传到 Rust，`slot_hit` 已在用）。
- 做法 2：一个小组件一个窗口。窗口数多了渲染进程不增（同源共用），但 DComp 开销和窗口管理复杂度上升，不推荐。
- 验收：A 步骤 2 的前后差；小组件拖动、吸附、多显示器、点击穿透行为不变（回归页 + winrel 真机）。
- 观感不变；要先问你确认再做，因为动到拖动与坐标。

### C. 设置窗口的 GPU 成本（卡点：设置窗口没有「直接打开某页」的入口，远程没法逐页采样，需先在 dev 构建加一个页参数或人工点页）（收益 ≈ 设置开着时 100 MB 级，低风险）

设置窗口开着多 144 MB，关掉立刻还（已是关窗销毁）。常驻影响小，但用户看「插件监控」页就要开设置，数字难看。

- 按 A 步骤 3 找最重的页面，再逐项处理：
  - `StickyIslandPreview` / `IslandPreview` 的 `backdrop-filter`（外观、主题页）：预览里的模糊改成用半透明纯色近似，或只在 hover 时开。
  - 页面离屏时 `display:none` 或不挂载（切页保留 DOM 的 tab 要改成懒挂载）。
  - 市场/插件列表大图用缩略图并限制同时解码数量，列表用虚拟滚动。
  - `OverviewStage`、`GlassStyleStrip` 的 `filter: blur` 动画改成只在进入时跑一次，结束后去掉 `filter`。
- 改动涉及动效，先加载 `fuyu-motion`。
- 另一个口径修正（零代价）：「插件监控」页把「网页渲染」拆成「页面 / GPU / 其他」，并注明「含设置窗口本身约 140 MB」，别让用户把它算成常驻。

### D. 主岛 GPU：收起闲置降档（试验项，需量）

主岛一直可见，现在的降档对它不生效。试验：收起且无交互超过 N 分钟，把主岛 WebView 的 `MemoryUsageTargetLevel` 设 Low，展开前恢复。官方 API 对可见 WebView 也允许设置。需要量：降档后 GPU / 渲染的实际降幅，以及展开动画是否掉帧。降幅不到 20 MB 就放弃。

### E. 剪贴板预热窗口（40–60 MB）

Windows 默认预热一个渲染进程换 Win+V 秒开（用户定，保留）。可选折中：预热但隐藏 10 分钟后 `TrySuspend`、Win+V 时 `Resume`。研究里实测挂起比 Low 只多省约 1 MB，**收益小，不建议做**；只在 A 步骤里量它的 GPU 贡献，若很大再议。

### F. 插件宿主（几十 MB，中等代价）

- 插件按需激活（`activationEvents`）：每个插件约 3–4 MB，已装多的人能省几十 MB。属插件平台第 3 版后续，单独立任务。
- 监控表加每个插件的 JS 堆列，让用户自己找出大户（`per-plugin-memory-monitoring.md`）。

### G. 长跑与泄漏防线（持续）

- 8 小时长跑进 `scripts/perf`，每次发版前跑一次，GPU 峰值与 GDI 句柄数作为门槛（GPU 回落到基线 +50 MB 内、GDI 不线性涨）。
- 监控 `WebView2Feedback#5536`（GDI 泄漏）和 `tauri#12724`（emit 泄漏）上游进展，修了就去掉我们的绕法。

## 不做

- `--disable-gpu`、`--renderer-process-limit`、定时 `EmptyWorkingSet`、固定版本 WebView2 Runtime、每插件一进程、多 webview 合并窗口：理由见研究文档，结论不变。
- 整体换前端框架：Seelen UI 一个界面 React→Svelte 才省约 10 MB，而浮屿的成本在渲染进程和合成层，不在框架体积。
- Mac 上的 WebKit 进程没有同类调参手段，Mac 侧只守现有规则（autoreleasepool、图标、孤儿进程）。

## 顺序和预期

| 步 | 内容 | 预期 | 需要你定 |
|---|---|---|---|
| 1 | A 补测量 | 无直接收益，决定后面 | 无 |
| 2 | C 的口径修正 + 逐页治理 | 设置开着时少约 50–100 MB | 视觉近似方案 |
| 3 | B 画布缩外包框 | 开小组件时少几十 MB，峰值更低（待 A 验证） | 行为改动，先问 |
| 4 | D 主岛降档试验 | 待量 | 无 |
| 5 | F 插件按需激活 | 几十 MB（装得多的人） | 另立任务 |
| 6 | G 长跑门槛 | 防回退 | 无 |

没有任何一项能把 GPU 进程压到别的应用那种 70–110 MB 的底噪；现实目标是**收起闲置 GPU ≤ 150 MB、开设置 ≤ 250 MB、峰值不超过 400 MB**，用 A 的数字确认可达再定。
