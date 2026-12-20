---
status: implemented
task: C204
last_reviewed: 2026-12-20
---

# 截图第五版：现状、缺口与计划

> 日期：2026-12-05；复核：2026-12-09（状态：实现已完成，剩真机验收）。5.0–5.5 开发子任务（C204.1–C204.15、C204.17–C204.20）已全部完成归档，[C204](/docs/tasks/0-archive/C/C204.md) 下仅剩 [C204.16](/docs/tasks/0-archive/C/C204.16.md)（双不同 DPI Windows 选区复用抽查），[C204.17](/docs/tasks/0-archive/C/C204.17.md)（装英语 OCR 识别器后的 Windows 实测）已于 2026-12-09 验收归档；下表第二节中的 C150.1/2/4/13、G1.39/40、D116 任务均已归档，未测真机项见统一真机验收清单。原问题：用户要「继续完善、扩展、优化截图功能，先出整个报告」。依据：代码审计（`src/desktop/ui/windows/screenshot/`、`src/desktop/ui/features/screenshot/`、`src/desktop/tauri/src/screenshot/`、`src/desktop/tauri/src/recording/`）、任务和 issue（C40、C41、C150、C191、G1.x、D88/D92/D124）、补充竞品调研（[screenshot-tools.md](../research/features/screenshot-tools.md)「2026-12-05 补充」）。前四版计划见 [screenshot-plan.md](history/screenshot-plan.md)，功能说明见 [screenshot.md](../features/screenshot.md)。用户 2026-12-05 已定，见末节「已定」。

## 结论

1. **功能面已经不缺大件**。第四版（C150）全部做完：贴图、长截图、自动打码、二维码、像素测量、历史识字搜索、窗口透明阴影、录屏、截图问 AI 都有，和 Snipaste、Shottr 持平，「截完发给 Agent / 待办 / 翻译 / 插件」这条链路仍然是别人没有的。
2. **下一步的重心是三件事，按顺序**：
   - **补验收欠账**：七项代码做完、真机没测（多数是 Windows 端），platforms.md 截图一行两端都还写着「开发中」。
   - **优化**：每次截图都新建 WebView 选区窗口、复制 / 保存在命令线程里同步编 PNG、保存时编两次、几个文件顶到行数上限、Mac 上标注字体写死成 Windows 字体。
   - **扩展**：只挑接得上现有 OCR / 翻译 / AI / 插件的高价值项——**标注编辑器补齐**（自定义颜色、填充、裁剪和扩画布）、**原位翻译**、**截图美化**、**上次区域 / 固定比例**、**保存格式**、**截图到待办顺手识字**（#1467）。
3. **不建议现在做**：表格 / 公式识别（要额外模型）、录屏后期编辑和摄像头小窗（另一类产品）、AI 自动命名归类、操作步骤生成教程。

## 一、现状

### 链路

| 环节 | 位置 |
|---|---|
| 快捷键 | Windows `src/desktop/tauri/src/screenshot/hotkeys.rs`（小键盘、PrintScreen 走 `win32/win_key_hook.rs`）；Mac `hotkeys_macos.rs` |
| 冻结 | `session.rs` 起线程，每块屏并行截图、同时枚举窗口和控件；截图在 `capture.rs`（先 GDI BitBlt，黑屏或独占全屏时退到 WGC，判黑在 `blank.rs`）、`capture_macos.rs`（ScreenCaptureKit） |
| 选区窗口 | `session.rs` 每块屏建一个 `screenshot-<n>`；前端 `src/desktop/ui/windows/screenshot/ScreenshotOverlay.tsx` 预取帧，`useScreenshotFrame.ts` 画到 canvas |
| 传帧 | Windows 走 WebView2 SharedBuffer（`mod.rs` `screenshot_frame`）；Mac 走 IPC 原始字节 |
| 标注 | `useAnnotations.ts`、`src/desktop/ui/features/screenshot/drawAnnotations.ts`；结束时只把标注盖到的区域光栅化成 patch 发回 Rust |
| 输出 | `mod.rs` `screenshot_finish` 分发：复制 / 保存 `output.rs`，贴图 `pin.rs`，历史 `remember`，长截图 `long.rs`，录屏转 `src/desktop/tauri/src/recording/` |

### 体量

| 部分 | 行数 | 贴近上限的文件 |
|---|---|---|
| `src/desktop/ui/windows/screenshot/`（33 个文件） | 3726 | `ScreenshotOverlay.tsx` **399 / 400** |
| `src/desktop/ui/features/screenshot/` | 4936 | `api.ts` 381 / 400 |
| `src/desktop/tauri/src/screenshot/` | 5168 | `mod.rs` 706 / 800、`session.rs` 506、`pin.rs` 445 |
| `src/desktop/tauri/src/recording/` | 1758 | — |

白名单里没有截图文件（白名单是空的）。`ScreenshotOverlay.tsx` 再加一行就超，第五版任何选区层的新功能都要先拆它。

### 两端差异

| 能力 | Windows | macOS |
|---|---|---|
| 识字 | WinRT OCR（短命子进程，D124.6） | Vision（子进程，首次加载慢几秒） |
| 控件识别 | UIA | AX（G1.40，没实测） |
| 窗口阴影导出 | 软件合成（`window_shadow.rs`） | 系统原生阴影 |
| 传帧 | 共享内存 | IPC 整帧复制一遍 |
| 独占全屏游戏 | 退到 WGC | 不需要 |
| PrintScreen 接管 | 有 | 不适用，设置项隐藏 |
| 标注字体 | 微软雅黑 UI | **写死的 Windows 字体，落回 sans-serif**（`drawAnnotations.ts:5`） |
| 录屏 | WGC + MP4，会录贴图 | ScreenCaptureKit + AssetWriter，默认整个浮屿都不录（G1.39 没实测） |

### 测试

Rust：`screenshot/tests.rs` 27 个、模块内 24 个、`recording/tests.rs` 21 个。前端：`tests/unit` 下 22 个 `screenshot-*.test.mjs`。回归页：overlay、pin、measure、card、history、ask、record、recording-notice。缺口：会话生命周期和多屏、`drawAnnotations` 的渲染结果、各个 hook。

## 二、验收欠账（代码做完、真机没测）

| 编号 | 内容 | 要在哪测 |
|---|---|---|
| C150.1 | 独占全屏游戏走 WGC 取帧（只在 Mac 上交叉编译过） | Windows |
| C150.2 | 共享内存传帧：端到端耗时、混合缩放 | Windows，两块不同缩放的屏 |
| C150.4 | 贴图增强 | Windows 多屏 |
| C150.13 | 液态玻璃「透出窗口」主题下截到岛面板（已写进 v0.3.15） | Windows |
| C191.6 | 截图问 AI 接真模型、本地模型、面板里按 `Esc`（#1362 已关，任务文件还是待做） | 两端 |
| G1.39 / G1.40 / G1.6 / G1.32 | Mac 录屏、控件吸附、截图整体、拖动提示 | Mac |
| G1.20 | Mac 外接屏上剪贴板的截屏隐藏（#383 已关，任务文件还是待做） | Mac 外接屏 |
| C135.3 | Win+Shift+S、本应用截图、OBS 里岛看不看得见 | Windows |
| D116 | 商店版（MSIX）回归截图 | Windows 商店版 |

另外 [platforms.md](platforms.md) 截图那一行两端都写「开发中」、最后验证「—」，验完要改成「已支持」并填日期。按 [ai-manual-test-runbook.md](../investigations/testing/ai-manual-test-runbook.md) 由 AI 在 Windows 测试机和本机上跑。

## 三、优化

### 性能

| 问题 | 位置 | 建议 |
|---|---|---|
| 每次截图都新建、结束就销毁 WebView 选区窗口；`prewarm` 是空函数 | `session.rs:319`、`capture.rs:18` | 每块屏留一个隐藏的选区窗口复用，清帧时释放像素（D88 修内存泄漏走的是销毁这条路，复用前要先保证 canvas 和帧缓冲每次清干净）；先量出「按快捷键到能选区」的耗时再决定，冷开 WebView2 通常是百毫秒级 |
| 复制 / 保存在 async 命令里同步编 PNG、生成 DIB、写文件、做缩略图 | `mod.rs:337-351` | 先关选区窗口、再把编码放进 `spawn_blocking`，岛上的卡片等编码完再出 |
| 保存时 PNG 编两次；贴图时历史编一次、`screenshot_pin_image` 再编一次 | `mod.rs:347` 与 `:421`、`:573` | 编一次，字节在保存、历史、贴图之间共用 |
| WGC 每次新建 D3D 设备 | `graphics_capture.rs:241` | 只在退到 WGC 时才走，频率低，留到量出来慢再改 |
| 历史列表冷启动持锁逐张全尺寸解码再做 base64 缩略图 | `history.rs:66-90` | 存历史时顺手写一张缩略图文件，列表只读缩略图 |
| Mac 传帧整帧复制 | `mod.rs:189` | 低优先：Mac 选区窗口大，可以试 asset 协议直接读 |

### 代码健康

- `screenshot_finish` 113 行（`mod.rs:261-374`），复制 / 保存在 finish、`deliver_long`、`pin_copy` / `pin_save` 三处重复，而且**贴图里复制、保存不写历史、也不通知岛**——行为不一致，算 bug。抽一个 `deliver(picture, action)` 给三处共用。
- 截图模块还是 `Result<_, String>`，录屏已经迁到 `UserError`，跟着迁。
- `ScreenshotOverlay.tsx` 399 行、`api.ts` 381 行：第五版加功能前先按职责拆（选区层 / 工具栏状态 / 输出动作）。
- 标注字体按平台取：Mac 用 `-apple-system, "PingFang SC"`。
- 补测试：多屏会话生命周期（Rust）、`drawAnnotations` 的像素快照（回归页）。

## 四、功能缺口

价值是对浮屿用户的判断；成本是粗估（小：一两个提交；中：一个任务；大：拆子任务）。

### 标注编辑器（缺口最集中）

现在颜色只有 8 个预设，粗细、字号、序号大小、马赛克强度共用一个 3 档；没有填充、透明度、字体、裁剪、扩画布、橡皮擦。

| 功能 | 谁有 | 价值 | 成本 |
|---|---|---|---|
| 自定义颜色（取色器 + 最近用过）、透明度 | Snipaste、PixPin、Shottr | 高 | 小 |
| 矩形 / 椭圆填充（实心、半透明）、文字描边或底色 | Snipaste、PixPin、CleanShot | 高 | 小 |
| 粗细和字号分开、连续可调（滚轮调） | Snipaste | 中 | 小 |
| 标注后裁剪、扩大画布（四边加白边或透明） | ShareX 22.4、Snow Shot、Shottr 1.10 | 中 | 中 |
| 放大镜标注（图上局部放大框） | ShareX 20 | 中 | 中 |
| 序号带箭头、全局计数；同类标注一键统一样式 | PixPin 3.5.4、Snagit 2026 | 低 | 小 |

### 截取方式

| 功能 | 谁有 | 价值 | 成本 |
|---|---|---|---|
| 上次区域（快捷键直接截上次的框） | ShareX、Snipaste | 高 | 小 |
| 固定比例 / 固定尺寸选区（按住 Shift 锁比例，输入宽高） | Snipaste、CleanShot | 中 | 小 |
| 横向长截图 | PixPin | 中 | 中（`stitch.rs` 改成可选方向） |
| 多区域一次截、多边形选区 | PixPin 3.5.1 | 低 | 中 |
| 截图时隐藏桌面图标 | CleanShot | 低 | 小（只 Mac 有意义） |

### 输出

| 功能 | 谁有 | 价值 | 成本 |
|---|---|---|---|
| 保存格式（PNG / JPEG / WebP）和质量（C41.6 收尾记下的） | 全部 | 中 | 小 |
| 文件名模板（日期、应用名、窗口标题） | PixPin 3.5.4、Shottr | 中 | 小（来源信息已经有了） |
| 「截完默认做什么」（复制 / 保存 / 两者 / 出工具栏）（C41.6 记下的） | ShareX、CleanShot | 中 | 小 |
| **截图美化**：边距、圆角、阴影、渐变或壁纸背景、固定比例 | ShareX 20/22、Xnapper、CleanShot、Shottr | 高 | 中 |

截图美化在 [screenshot-plan.md](history/screenshot-plan.md) 里定过「不做」。现在 ShareX 也加了，而且我们已经有窗口透明阴影导出，背景这一步只是在外面再包一层；建议改成做，见下面「要你拍板」。

### 识别和 AI

| 功能 | 谁有 | 价值 | 成本 |
|---|---|---|---|
| **原位翻译**：译文盖回原图原位置，可开关对照 | PixPin（会员）、Snow Shot | 高 | 中：OCR 已经给出每行的框，翻译走现有快捷翻译服务，按框在 canvas 上盖底色写译文 |
| **截图到待办顺手识字**（#1467，群反馈 FB-52）：「建成待办」时把识出的文字写进备注，可按图里文字搜 | 无 | 高（有真实用户在等） | 小 |
| OCR 结果按段落 / 列排版后再复制 | PixPin、ShareX 22.5 | 中 | 小 |
| 表格识别转 Excel、公式转 LaTeX | PixPin 会员 | 中 | 大（要模型，或走截图问 AI 的看图模型） |
| AI 自动命名、打标签 | ScreenSnapAI 等 | 低 | 中 |

表格 / 公式可以先用「截图问 AI」加两个预设问题（「转成表格」「转成 LaTeX」）兜住，不单独做识别模型。

### 贴图

| 功能 | 谁有 | 价值 | 成本 |
|---|---|---|---|
| 贴图上裁剪 | Snipaste | 中 | 小（标注模式里加裁剪） |
| 贴图里直接选中文字 | PixPin | 中 | 中（OCR 框叠一层透明文字） |
| 贴文字、颜色、剪贴板内容为贴图 | Snipaste、PixPin | 中 | 小（剪贴板历史里加「贴到屏幕上」） |
| 多张贴图拼成一张 | PixPin 3.7.3 | 低 | 中 |

### 录屏

暂停 / 继续已经有。摄像头小窗、按键显示、跟光标放大、后期剪辑（CleanShot X 5 Studio Mode、ShareX 22）是另一类产品，**不建议做**。

## 五、建议的批次

| 批次 | 内容 | 说明 |
|---|---|---|
| **5.0 补账** | 第二节的真机验收全跑一遍；修 platforms.md；贴图复制 / 保存不进历史的不一致 | 先做，后面优化要有基线数据 |
| **5.1 优化** | 先量「快捷键 → 能选区」和「Enter → 剪贴板可用」的耗时（Windows、Mac 各一组）；输出路径合一并移到后台线程、只编一次；拆 `ScreenshotOverlay.tsx` 和 `api.ts`；Mac 标注字体；迁 `UserError`；历史缩略图落盘；看数据决定是否复用选区窗口 | 搬迁和改写分开提交 |
| **5.2 标注编辑器** | 自定义颜色和透明度、填充、粗细字号分开可调、裁剪和扩画布、放大镜标注 | 贴图标注共用同一套，一起受益 |
| **5.3 截取与输出** | 上次区域、固定比例、保存格式和质量、文件名模板、截完默认动作、横向长截图 | 都是小件，可以并行 |
| **5.4 识别与 AI** | #1467 截图到待办识字、原位翻译、OCR 段落排版、问 AI 预设「转表格 / 转 LaTeX」 | 原位翻译不发图，只发识出的文字 |
| **5.5 美化** | 背景、边距、圆角、阴影、比例预设（需你同意推翻「不做」） | 放在保存、复制、贴图前的一个可选面板 |

5.2、5.3、5.4 互不依赖，5.1 拆完文件后可以分给三个会话并行。

## 六、已定（2026-12-05）

用户定：五批全做，总任务 [C204](/docs/tasks/0-archive/C/C204.md)（#1479），子任务 C204.1–C204.6 对应 5.0–5.5。

1. **截图美化**：做，推翻第一版计划的「不做」。
2. **原位翻译**：只把识出的文字发给快捷翻译服务，在本机把译文画回去，不发图。
3. **选区窗口复用**：C204.2 先量耗时，按数据定。
4. **范围**：五批全做。C204.2 先做；C204.3–C204.6 等它拆完文件后再开工，它们都会改工具栏、设置页和 `src/desktop/ui/i18n/sections/screenshot.ts`，同时做的会话先对齐再改。
