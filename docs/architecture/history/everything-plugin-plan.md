# 万物皆插件（Everything is a Plugin）三阶段演进计划与 Todo 总表（E122）

> **状态**：Stage 1（8/8，已合入 PR #2033）与 Stage 2（5/5）及 Stage 3 全部任务（`E122.14`–`E122.18`）均已完成（总进度 **18/18**，2026-12-14 核对提交）。  
> **父任务**：[E122](/docs/tasks/0-archive/E/E122.md)（GitHub [#2014](https://github.com/TixXin/fuyu/issues/2014)）  
> **审查依据**：[万物皆插件代码级穿透审查报告](/docs/research/plugin/everything-plugin-parity-audit.md)（基于 `HEAD` `5c76c3db0`）  
> **关联路线**：衔接 [E119 新电脑必装路线](/docs/tasks/0-archive/E/E119.md)、[E113.11 后台搬出岛窗口](/docs/tasks/E/E113.11.md) 与 [GPUI 版方案](/docs/architecture/history/gpui-shell-plan.md)（[E121](/docs/tasks/0-archive/E/E121.md)）。

---

## 一、已拍板的 5 项核心架构取舍（2026-12-12）

用户确认「都做」，全部采用审查报告第五节的推荐选项：

| # | 取舍题 | 已定方案 | 落地对应任务 |
|---|---|---|---|
| **1** | 灵动岛注意力资源（呼吸灯/探出/主行） | **开放声明式 `island.surface/v1`**，实行严格分层优先级（第三方硬封顶在系统硬件与内置紧急之下）、防抖配额与设置页按插件开关；禁止自由 React 注入收起条主行 | `E122.5` |
| **2** | 自由 React 插槽 vs 声明式视图 / GPUI 定位 | **冻结 WebView 自由 React 插槽扩张、双轨并行**：只修已有 Bug，新投入押在统一跨端协议 `fuyu-view/v1`（`@fuyu/plugin-view`）；标准面板优先声明式（原生跑全端），复杂画布保留 WebView 窗口 | `E122.4`、`E122.17`、`E122.18` |
| **3** | 29 个内置功能的 `replaces` 深度 | **分层同权**：高替换价值领域（翻译/AI/歌词/日历/计时/提醒/搜索/剪贴板）补齐 `replaces` 闭环与接缝移交；重性能硬件能力（截图抓屏/OCR/原生拖出）开放底层原语服务而不强拆内置性能路径 | `E122.1`、`E122.7`、`E122.8`、`E122.10` |
| **4** | 主宿主进程/线程隔离深度 | **按需分级隔离**：先修 WebView 惰性加载漏洞与有状态休眠，再落三域隔离（内置核心宿主 + 第三方轻量 `worker_threads` 池配 `resourceLimits` + 重型/受限独立进程） | `E122.14`、`E122.15`、`E122.16` |
| **5** | 团队私有源与手动 `.fuyu` 包信任边界 | **按信任根分级**：官方源与官方验签离线 `.fuyu` 进主宿主；未审团队源与未签名手动包默认进受限宿主，在安装确认弹窗列出受限项并提供一键信任，升级同签名包保留信任 | `E122.1`、`E122.8` |

---

## 二、总 Todo 清单与任务映射（共 18 项子任务）

### Stage 1：抹平特权与止血（8 项，近期优先）

> **阶段验收标准**：消除全部 P0/P1 DX 暗坑与静默数据丢失风险；第三方能写出具备呼吸灯/进度环/悬浮卡/无框 `NSPanel` 叠层的重度插件；`replaces` 在独立窗口和设置页真正闭环；信任边界逻辑自洽。

- [x] **E122.1**（[#2015](https://github.com/TixXin/fuyu/issues/2015)，`84cc0b41e`）**P0 止血修复**：SDK 发包补全 5 模板、`installer.mjs` 升级保 `trusted`、`peer.mjs` 补 `tray`/`uri` 与修正 `secrets`/`accounts` 报错、`windowServices.has` 查 `host`、补 `reminders/v1` 宿主提供方
  - 主要改动：`scripts/plugins-v3/pack-npm-sdk.mjs`、`packages/plugin-cli/src/installer.mjs`、`packages/plugin-base/src/host/peer.mjs`、`packages/plugin-base/src/host/secrets.mjs`、`accounts.mjs`、`packages/plugin-base/src/client/window-services.mjs`、`src/desktop/ui/features/timer/host/index.mjs`
  - 依赖：无（可立即并行开工）
- [x] **E122.2**（[#2016](https://github.com/TixXin/fuyu/issues/2016)，`1522268f8` + `ac41b92f4`）**P0 升版数据安全**：新增 `onUpgrade` 迁移钩子、`plugin-config/v1` 保护旧配置键与 `readRaw()`、`ctx.storage` 补插件 `schemaVersion`
  - 主要改动：`packages/plugin-base/src/host/plugin-config.mjs`、`plugin-storage.mjs`、`kernel.mjs`、`packages/plugin-manifest/`、`src/desktop/ui/windows/settings/PluginSchemaForm.tsx`
  - 依赖：无（可立即并行开工）
- [x] **E122.3**（[#2017](https://github.com/TixXin/fuyu/issues/2017)，`332588fc7`）**P1 Dev 调试与分离式热重载**：跨边界堆栈透传、客户端 dev sourcemap + `NODE_ENV="development"`、宿主 `--enable-source-maps`、修 `HostCallError` 日志归属、拆分 `hostToken`/`clientToken` 与 CSS 无卸载热替换
  - 主要改动：`packages/plugin-cli/src/dev.mjs`、`build.mjs`、`bundle.mjs`、`packages/plugin-base/src/host/versioned.mjs`、`services.mjs`、`sockets.mjs`、`packages/plugin-base/src/client/dev-log.mjs`、`connection.mjs`、`src/desktop/tauri/src/plugin_kernel/mod.rs`
  - 依赖：无（可立即并行开工）
- [x] **E122.4**（[#2018](https://github.com/TixXin/fuyu/issues/2018)，`dcd672f8b`）**P1 CSS 隔离与公开类型补齐**：`scopeCss` 补 `@keyframes`/`@font-face`/`@property`/`@scope` 并收紧 `HOST_ANCESTOR`、`FuyuPortal` 浅色根容器修复、拆分 `HostContext`/`WindowContext`、清 `slot-props.d.mts` 的 `never`、导出 `usePluginLocale` 与 `HostCallError`
  - 主要改动：`packages/plugin-cli/src/scopeCss.mjs`、`packages/plugin-base/src/client/ui/portal.mjs`、`index.d.mts`、`slot-props.d.mts`、`protocol.mjs`、`scripts/plugins-v3/pack-npm-sdk.mjs`、`src/desktop/ui/windows/`
  - 依赖：无（与 `E122.1` 仅共用 `pack-npm-sdk.mjs`，错开提交或按部分提交）
- [x] **E122.5**（[#2019](https://github.com/TixXin/fuyu/issues/2019)，`2ae02f55`）**P0 岛体同权核心**：开放声明式 `island.surface/v1`（主行/呼吸灯/进度环/悬浮卡/受控探出）、解耦 `island.collapsed-center/v1`、清理 4 个死槽与 1 个陷阱槽及内部 props 泄漏
  - 主要改动：`packages/plugin-services/`、`packages/plugin-base/src/protocol.mjs`、`src/desktop/ui/features/plugin-kernel/`、`src/desktop/ui/features/center-pattern/`、`src/desktop/ui/windows/island/`、`src/desktop/ui/windows/settings/`
  - 依赖：无（公共定义先单独提交）
- [x] **E122.6**（[#2020](https://github.com/TixXin/fuyu/issues/2020)，`cd18f2d2b`）**P0 窗口与热键同权**：`ctx.windows` 支持 macOS `NSPanel`（`nonActivating`/`aboveFullscreen`）、无框 `frameless`、`contentProtected`、`opacity`、光标锚定、`interactiveRects`；全局热键支持 `focusIsland`/`captureSelection`/`when.app`
  - 主要改动：`packages/plugin-base/src/host/windows.mjs`、`packages/plugin-manifest/`、`src/desktop/tauri/src/plugin_kernel/plugin_windows*.rs`、`keybindings.rs`、`src/desktop/tauri/src/macos/island_panel.rs`、`src/desktop/ui/windows/plugin-window/PluginWindowApp.tsx`
  - 依赖：无（涉及 Rust 双端编译，合入前须跑 `pnpm mq:try --wait`）
- [x] **E122.7**（[#2021](https://github.com/TixXin/fuyu/issues/2021)，`c2d51ffbb`）**P1 高频底层原语服务**：`media/v1` 补封面与多会话控制、`clipboard/v1` 补富条目与变更事件、新增受权限门控的 `capture/v1`、`ocr/v1`、`drag/v1`
  - 主要改动：`packages/plugin-services/`、`packages/plugin-manifest/`、`src/desktop/tauri/src/`（`screenshot` / `clipboard_history` / `media` / `plugin_kernel`）、`src/desktop/ui/features/media/host/`、`clipboard/host/`、`screenshot/host/`
  - 依赖：无（公共服务定义先单独提交）
- [x] **E122.8**（[#2022](https://github.com/TixXin/fuyu/issues/2022)，`d1057e8a`）**P1 `replaces` 闭环与信任边界重划**：`translation`/`screenshot` 独立窗接入轻量 `hostProxy`、设置页新增服务接管管理视图、按信任根重划团队源/离线验签包/未签名手动包分层及安装确认引导
  - 主要改动：`src/desktop/ui/windows/translation/`、`screenshot/`、`settings/`、`src/desktop/ui/features/updater/host/marketInstall.mjs`、`marketPackageSignature.mjs`、`packages/plugin-base/src/host/peer.mjs`
  - 依赖：建议在 `E122.1` 之后（复用 `peer` 与 `windowServices.has` 修复）

---

### Stage 2：开放编排与去壳层硬化（5 项，中期放大器）

> **阶段验收标准**：第三方插件可互开扩展点、旧内置接缝不再因 `replaces` 孤儿化；任意插件间可通过语义载荷与 `.fuyu-action` v2 自由串联；主题/吉祥物/音效与拖放/手势全面插件化。

- [x] **E122.9**（[#2023](https://github.com/TixXin/fuyu/issues/2023)，`2174f8cd`）**一等第三方扩展点公共定义**：`ctx.extensions`、`fuyu.extensionPoints` 与 `fuyu.contributes`（JSON Schema 校验、自动清理、跨进程回调）
  - 主要改动：`packages/plugin-manifest/`、`packages/plugin-base/src/host/extensions.mjs`、`protocol.mjs`、`packages/plugin-cli/src/check.mjs`、`packages/plugin-review/`
  - 依赖：无（Stage 2 公共定义先行）
- [x] **E122.10**（[#2024](https://github.com/TixXin/fuyu/issues/2024)，`3c284f590`）**内置接缝迁入与接管**：9 个内置 `EXTENSION_POINTS` 迁至 `ctx.extensions` 并支持 `replaces` 自动移交接缝消费权
  - 主要改动：`src/desktop/ui/features/*/host/`（9 个接缝宿主）、`packages/plugin-base/src/host/services.mjs`
  - 依赖：`E122.9`
- [x] **E122.11**（[#2025](https://github.com/TixXin/fuyu/issues/2025)，`4227762fc`）**语义化数据总线与跨插件编排**：命令 `accepts`/`produces`、`intents/v1`、全表面「发送到…」动作面板、跨插件 `command-view` 跳转、`.fuyu-action` v2（结构化 `TypedValue` + `branch` + `service` 步骤）
  - 主要改动：`packages/plugin-manifest/`、`packages/plugin-services/`、`packages/plugin-market/src/actions/`、`src/desktop/ui/features/actions/host/`、`src/desktop/ui/features/search/command-view/`、`clipboard/`、`screenshot/`
  - 依赖：无（可与 `E122.9` 并行）
- [x] **E122.12**（[#2026](https://github.com/TixXin/fuyu/issues/2026)，`61599fa7`）**视觉与音效插件化**：零代码声明式主题/吉祥物/音效资产贡献、扩充 `appearance/v1`、新增 `sound/v1` 并清理 `sound_packs.rs` 死桩、吉祥物多源心情接缝
  - 主要改动：`packages/plugin-manifest/`、`packages/plugin-services/`、`src/desktop/tauri/src/agent_status/sound_packs.rs`、`pets/mod.rs`、`theme_market.rs`、`src/desktop/ui/features/theme-market/`、`center-pattern/`
  - 依赖：无（可与 `E122.9` 并行）
- [x] **E122.13**（[#2027](https://github.com/TixXin/fuyu/issues/2027)，`f345d9f04`）**拖放网关与手势去硬化**：拖放网关脱离 `file-shelf` 开关并支持目录/文本/URL/图片落点；开放收起条双击、中键、滚轮手势命令绑定
  - 主要改动：`src/desktop/ui/features/file-shelf/`、`updater/shell-open/`、`src/desktop/ui/windows/island/IslandCollapsedBar.tsx`、`IslandShell.tsx`、`src/desktop/tauri/src/shell_integration/`
  - 依赖：无（若 `E122.11` 落地后可复用 `accepts` 匹配）

---

### Stage 3：弹性内核与跨壳层统一表面（5 项，长期护城河）

> **阶段验收标准**：100 个休眠插件在 WebView 与 Node 侧近零常驻开销；单插件死循环/OOM 不拖垮主岛；所有声明式表面收敛到单一 `fuyu-view/v1` 且托盘彻底去 WebView 化，无缝承接 GPUI 原生壳层。

- [x] **E122.14**（[#2028](https://github.com/TixXin/fuyu/issues/2028)，`fb8e9f5c6`）**真·惰性客户端加载**：静态清单元数据驱动窗口插槽列表、修 `kernel.mjs:94` 消除 `dormant` 插件预加载、拆离 `desktop` 与 `island` 运行时
  - 主要改动：`packages/plugin-base/src/host/kernel.mjs`、`clients.mjs`、`packages/plugin-base/src/client/loader.mjs`、`src/desktop/ui/features/plugin-kernel/runtime.ts`、`slots.ts`、`src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp.tsx`
  - 依赖：无
- [x] **E122.15**（[#2029](https://github.com/TixXin/fuyu/issues/2029)，`e59f546eb`）**有状态休眠普及**：`ctx.lifecycle.onSuspend`/`onResume` 状态快照、`IdleUnload.keeps()` 补查 `CommandViews.open`、`builtins.mjs` 透传 `idleUnload`、官方/内置插件迁入休眠
  - 主要改动：`packages/plugin-base/src/host/idle-unload.mjs`、`builtins.mjs`、`command-views-host.mjs`、`plugins/v3/official/`
  - 依赖：`E122.14`
- [x] **E122.16**（[#2030](https://github.com/TixXin/fuyu/issues/2030)，`1f1c31070`）**分级故障域与资源隔离**：受限宿主按插件目录隔离 + 代理域名真拦截；主宿主三域隔离（内置核心 + 第三方轻量 `worker_threads` 池配 `resourceLimits` + `isolation: "process"` 重插件独立进程）
  - 主要改动：`src/desktop/tauri/src/plugin_kernel/restricted.rs`、`mod.rs`、`packages/plugin-base/src/host/peer.mjs`、`kernel.mjs`、新增 Worker 池模块
  - 依赖：`E122.14`、`E122.15`
- [x] **E122.17**（[#2031](https://github.com/TixXin/fuyu/issues/2031)，`90862798d`）**统一声明式表面协议 `fuyu-view/v1`**：新建 `@fuyu/plugin-view`（统一 Tone、Action、分级视图原语）、渲染器 `capabilities` 与降级规范、`fuyu-plugin preview` 多表面预览
  - 主要改动：`packages/plugin-view/`（新建）、`packages/plugin-manifest/`、`packages/plugin-cli/src/preview*`、`docs/plugins/`
  - 依赖：无（可提前启动原型，与 `E121` GPUI 推进对齐）
- [x] **E122.18**（[#2032](https://github.com/TixXin/fuyu/issues/2032)，`21283b726`）**全端表面收敛与去 WebView 桥**：Rust 托盘直调宿主 `service.call`（砍掉唤醒 `main` WebView 与 `window.eval(localStorage)`）、快速面板/托盘/手机统一迁入 `fuyu-view/v1` 并对接 GPUI 壳层
  - 主要改动：`src/desktop/tauri/src/tray_menu/`、`plugin_kernel/`、`src/desktop/ui/features/search/`、`plugins/v3/official/mobile-bridge/`、`src/mobile/src/ui/computer/`
  - 依赖：`E122.17`、`E113.11`

---

## 三、依赖关系与推荐并行波次

```mermaid
flowchart LR
  subgraph S1["Stage 1：抹平特权与止血"]
    E1["E122.1 P0止血"] --> E8["E122.8 replaces闭环+信任边界"]
    E2["E122.2 onUpgrade+保旧配置"]
    E3["E122.3 Dev堆栈+分离重载"]
    E4["E122.4 CSS+Portal+类型拆分"]
    E5["E122.5 island.surface/v1+清死槽"]
    E6["E122.6 NSPanel窗口+热键"]
    E7["E122.7 富服务+底层原语"]
  end
  subgraph S2["Stage 2：开放编排与去硬化"]
    E9["E122.9 第三方扩展点"] --> E10["E122.10 内置9接缝迁入"]
    E11["E122.11 intents+action v2"]
    E12["E122.12 主题/吉祥物/音效"]
    E13["E122.13 拖放网关+手势"]
  end
  subgraph S3["Stage 3：弹性内核与跨壳层"]
    E14["E122.14 惰性客户端加载"] --> E15["E122.15 有状态休眠"]
    E15 --> E16["E122.16 三域故障隔离"]
    E17["E122.17 fuyu-view/v1"] --> E18["E122.18 全端收敛+去WebView"]
    E113["E113.11 后台搬出岛"] --> E18
  end
```

### 推荐并行排程（多会话无冲突波次）

| 波次 | 并行任务 | 协调注意事项 |
|---|---|---|
| **Wave 1（立即止血）** | `E122.1` + `E122.2` + `E122.3` + `E122.4` | `E122.1` 与 `E122.4` 都会动 `pack-npm-sdk.mjs`，由 `E122.1` 先单独提交该文件 |
| **Wave 2（核心同权）** | `E122.5` + `E122.6` + `E122.7` + `E122.8` | 涉及 `@fuyu/plugin-manifest` / `plugin-services` / `protocol.mjs` 的公共定义，按 [v3-workflow.md](/docs/architecture/plugins/v3-workflow.md)「几个会话一起做」单独先提交定义 |
| **Wave 3（开放编排）** | `E122.9` + `E122.11` + `E122.12` + `E122.13` → `E122.10` | `E122.9` 合入后立即启动 `E122.10`；`E122.11` 与 `E122.13` 协商好 `accepts` 载荷格式 |
| **Wave 4（弹性与统一表面）** | `E122.14` + `E122.17` → `E122.15` → `E122.16` & `E122.18` | `E122.18` 与 `E113.11`、`E121`（GPUI 阶段 1+）对齐协议版本，避免重复造桥 |

---

## 四、公共定义、验证与对外动作门禁

1. **公共定义先单独提交**：凡修改 `packages/plugin-manifest/`、`packages/plugin-services/`、`packages/plugin-base/src/protocol.mjs`、`packages/plugin-view/` 的任务，优先把 schema/类型/协议常量单独提交，避免多会话合并冲突。
2. **Rust 与跨平台验证**：`E122.3`、`E122.6`、`E122.7`、`E122.12`、`E122.13`、`E122.16`、`E122.18` 改动 Rust 或桌面窗口能力，推手合入前按规范跑 `pnpm mq:try --wait`（确保 Windows CI `rust` 绿灯），Mac/Win 另一端测不到的行为记入实测清单。
3. **契约文档同步**：新增服务、清单字段、权限、命令行参数或本地文件时，在同一提交同步更新 `docs/architecture/contracts.md`、`docs/architecture/platforms.md` 与 `docs/plugins/services-and-slots.md`。
4. **先问用户再做的对外动作**：发布新版本 `fuyu-plugin` / `create-fuyu-plugin` npm 包、修改 `TixXin/fuyu-plugins` 市场审核规则或索引字段，一律先征得用户同意再执行。
