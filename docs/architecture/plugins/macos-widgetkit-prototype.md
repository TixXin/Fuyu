---
status: active
last_reviewed: 2026-12-21
---

# macOS WidgetKit 原型架构、打包签名顺序与 E125.18 接入清单

> 对应任务：[E125.17](../../tasks/0-archive/E/E125.17.md)（#2228，开发原型与构建集成）与下游真机签名验收任务 [E125.18](../../tasks/0-archive/E/E125.18.md)（#2229，`needs: user`）。依据 [极简主体改造计划](../history/micro-shell-plan.md) 阶段 2.6 与调研 [micro-shell-and-foundation-plugins.md](../../research/plugin/micro-shell-and-foundation-plugins.md) 4.6 节。

## 一、架构与安全边界

macOS WidgetKit 不允许在扩展中运行 WebView 或在渲染时常驻自定义进程，且扩展种类在编译期固定。浮屿采用「单一通用 SwiftUI 扩展 `FuyuWidgets.appex` + 主程序 `fuyu-view/v1` 快照桥」双轨架构：

1. **协议与清单（`@fuyu/plugin-view` & `@fuyu/plugin-manifest`）**：
   - `VIEW_SURFACES` 新增 `"macos-widget"` 表面：支持 `metric`、`list`、`controls`、`stack` 四类块；交互控件仅 `button` 与 `toggle`；`supportsConfirm: true`（保留动作 `confirm` 字段供主程序回传执行前弹出原生确认框，不静默剥离）；列表按 `small` / `medium` / `large` 三档尺寸分别限制 3 / 4 / 10 条；`ViewDocument` 支持可选 `timeline` 字段（最多 24 帧未来时间戳画面，每帧独立执行能力裁剪）。
   - 插件在 `package.json` 顶层声明 `fuyu.surfaces: ["macos-widget"]`，且需要在小组件上绑定的命令必须在 `fuyu.commands[]` 对应条目上显式声明 `surfaces: ["macos-widget"]`（未在顶层 `fuyu.surfaces` 声明时清单校验报 `command-surface-undeclared`）。`@fuyu/weather`（1.10.0+）已接入主城市实时天气、按城市当地时区换算的逐小时 `timeline` 与 `refresh` 动作。
2. **主程序快照桥与资源上限（`crates/fuyu-kernel/src/plugin_kernel/macos_widgets/` & `src/macos/widgetkit.rs`）**：
   - 宿主扩展 `PluginMacosWidgets`（非 macOS 平台直接短路跳过，零序列化与 RPC 开销）校验插件的 `fuyu.surfaces` 声明、`fuyu-view/v1` 结构及 `fuyu.commands[].surfaces` 命令级白名单后，生成 `small` / `medium` / `large` 三档变体发往 Rust `pluginKernel.macosWidgetSetView`。
   - **全局锁外预处理与上限控制**：
     - 卡片数量上限：每插件最多 **8 张**活跃卡（`MAX_CARDS_PER_PLUGIN = 8`），全局最多 **64 张**卡（`MAX_TOTAL_CARDS = 64`）。
     - 图片解码与孤儿清理：宿主内联图标限 ≤ 512 KB；Rust 在获取全局 `STATE` 锁**之前**调用 `prepare_card_variants`，校验源图尺寸 ≤ 1024×1024（≤ 768 KB）、单卡最多 16 张唯一图，且同一张 `data:image/*` 在三档变体间仅解码一次并预缩放为 ≤ 128×128 PNG，剥离未内联远程外部 URL；每次落盘与删卡后自动清理 `images/` 下无任何卡片引用的孤儿 PNG。
     - 写盘上限与校验：锁外对三档变体执行 `ViewDocument::validate()` 并限制变体总输入 ≤ 256 KB、单卡文件 ≤ 128 KB、`index.json` ≤ 64 KB、单次总写盘字节 ≤ 256 KB；私有绑定表 `<fuyuHome>/macos-widgets-bindings.json` 仅在动作绑定实际变化时重写。
   - **5 分钟刷新合并与插件卸载占位**：`ReloadCoalescer` 合并同一张卡 5 分钟内的普通插件推送，经带 `autoreleasepool` 的薄 Swift 静态库桥（`src/desktop/tauri/macos/widgetkit_bridge.swift`，macOS 构建需安装 Xcode 16+ / macOS 15 SDK 的 `xcrun swiftc`）调用 `WidgetCenter.shared.reloadTimelines(ofKind: "FuyuCardWidget")`；用户点击回传与插件卸载立即刷新。宿主等待插件加载任务稳定后再执行 `macosWidgetReconcile`，将已卸载插件重写为 `status: "removed"` 占位并吊销绑定。
   - **选卡防冒充与隐私提醒**：非 `@fuyu/` 作用域的第三方插件在系统小组件选卡列表中显示完整包名作用域（如 `天气 (@someone/weather) · 标题`）；共享容器内快照与动作参数为明文 JSON，插件不得写入令牌、密钥或敏感隐私数据。
3. **点击回传、深链来源校验与确认闸门**：
   - **应用运行时**：`FuyuWidgetActionIntent` 在 `<shared_dir>/requests/<reqId>.json` 原子写入请求并发送 Darwin 通知 `com.tixxin.fuyu.widgets.action` → 主程序消费并删除请求文件、做 5 分钟新鲜度与 256 容量环形去重、反查私有绑定表。
   - **应用未运行时（`fuyu://widget/action` 来源校验）**：主程序在受 App Group 保护的共享容器内生成 `0600` 权限随机密钥 `<shared_dir>/.widget-secret`。扩展检测到主程序未运行时，在写入 `requests/<reqId>.json` 后读取 `.widget-secret`，打开 `fuyu://widget/action?card=<cardKey>&action=<actionId>&req=<reqId>&token=<secret>[&toggle=true|false]` 唤醒浮屿（早于 `plugin_kernel::init` 到达的冷启动深链会先进入有界暂存队列，待宿主桥就绪后立即消费）。主程序通过 `consume_verified_deep_link` 强制校验：① 必须携带 `req` 与匹配的 `.widget-secret`（常量时间比对）；② `<shared_dir>/requests/<reqId>.json` 必须真实存在且字段完全一致。外部网页或无同一 App Group 权限的第三方应用既无法读取 `.widget-secret` 也无法写入 `requests/`，伪造链接一律被拒。
   - **确认不绕过与宿主二次把关**：凡带有 `confirm` 字段，或标记为 `destructive: true` / `tone: "danger"` / `safetyLevel: "control"` 的动作，无论经点击请求还是深链唤醒，在执行前均必须通过原生模态确认框经用户确认（取消即丢弃）；确认后经专用宿主 RPC `macosWidgetAction` 二次核对当前已安装清单的 `fuyu.commands[].surfaces` 才执行命令。

## 二、发版隔离与显式打包开关（默认关闭）

本模块当前处于阶段 2.6 技术验证原型，**默认不进入正式发版构建与常规本地构建**：

- 发版共用的 `src/desktop/tauri/tauri.bundle-macos.conf.json`、`.github/workflows/release-macos.yml` 与 `scripts/release/mac-local.mjs` **不包含** `FuyuWidgets.appex`，现有发版流程零改动、不受影响。
- 扩展打包映射独立存放在 `src/desktop/tauri/tauri.widgets-macos.conf.json`（将 `target/fuyu-widgets/FuyuWidgets.appex` 映入 `PlugIns/FuyuWidgets.appex`）。
- `scripts/build/build-app-macos.mjs` 默认关闭小组件扩展构建，并在默认 `checkBuiltApp` 中主动拒绝意外混入 `Contents/PlugIns/FuyuWidgets.appex` 的包；仅当显式设置环境变量 `FUYU_ENABLE_MACOS_WIDGETS=1` 时，才编译 `FuyuWidgets.appex`、叠加 `tauri.widgets-macos.conf.json` 并执行由内向外的分层签名与校验。

## 三、共享目录与本地 ad-hoc 签名的沙盒限制说明

macOS 非 App Store（Developer ID）分发的 App Group 标识符必须以 `<TEAM_ID>.` 开头（`<TEAM_ID>.com.tixxin.fuyu.widgets`）。主程序与扩展按以下三级顺序解析目录：

1. 环境变量 `FUYU_WIDGET_SHARED_DIR`（供本机命令行工具与自动化单测模拟共享容器）；
2. `Info.plist` 中的 `FuyuWidgetAppGroup`（真实 `<TEAM_ID>.com.tixxin.fuyu.widgets` App Group 容器 `<container>/fuyu-widgets/`）；
3. 无 App Group 时的回退路径 `Library/Application Support/com.tixxin.fuyu.widgets-dev`。

> **重要限制（为什么本地无 Team ID 的 ad-hoc 签名下桌面小组件只显示示例卡）**：
> `FuyuWidgets.appex` 必须开启 App Sandbox（`com.apple.security.app-sandbox = true`）。在没有 Apple Developer Team ID 的本地 ad-hoc（`-`）签名下，macOS 不允许挂载未授权的 `application-groups` entitlement；此时扩展进程内的 `homeDirectoryForCurrentUser` 指向其独立沙盒容器 `~/Library/Containers/com.tixxin.fuyu.widgets/Data/...`，无法读取非沙盒主程序写入的真实用户目录，因此桌面上只能看到内置示例天气卡。
> 快照生成、时区换算、Swift `SharedWidgetStore` 解码与深链来源校验均已在自动化单测中通过模拟数据源与 `FUYU_WIDGET_SHARED_DIR` 跑通；**真正的桌面主程序 ↔ 沙盒扩展跨进程 App Group 数据链路与冷启动唤醒留待 E125.18 使用真实 Developer ID 与 Team ID 签名公证后验收**。

## 四、分层签名铁律与给 E125.18 的真机签名公证步骤

macOS 要求 `.appex` 必须开启 App Sandbox，而浮屿主程序必须保持非沙盒，因此**严禁对 `Fuyu.app` 使用 `codesign --deep` 签名**。在具备 Apple Developer ID Application 证书、10 位 Team ID 与 `notarytool` API 密钥的 Mac 真机（macOS 15+，Xcode 16+）上按序执行（也可运行 `node scripts/macos/widgetkit-extension.mjs steps` 查看）：

1. **配置签名环境变量并开启显式打包开关**：
   ```bash
   export APPLE_SIGNING_IDENTITY="Developer ID Application: <你的证书名> (<TEAM_ID>)"
   export APPLE_TEAM_ID="<10位大写字母数字TEAM_ID>"
   export APPLE_API_ISSUER="<App Store Connect Issuer UUID>"
   export APPLE_API_KEY="<Key ID>"
   export APPLE_API_KEY_PATH="<AuthKey_xxx.p8 路径>"
   export FUYU_ENABLE_MACOS_WIDGETS=1
   ```
2. **携带真实 App Group 与显式开关构建 `Fuyu.app`**：
   ```bash
   node scripts/macos/widgetkit-extension.mjs build --force --team-id "$APPLE_TEAM_ID"
   FUYU_ENABLE_MACOS_WIDGETS=1 pnpm build:exe
   ```
   `scripts/build/build-app-macos.mjs` 会自动叠加 `src/desktop/tauri/tauri.widgets-macos.conf.json`，用 `plutil` 将 `<TEAM_ID>.com.tixxin.fuyu.widgets` 注入主程序与扩展的 `Info.plist`（`FuyuWidgetAppGroup`），生成双方独立 entitlements，严格按「先签内层框架/辅助二进制 → 再签 `FuyuWidgets.appex`（App Sandbox + App Group）→ 最后签 `Fuyu.app`（非沙盒 + App Group）」重签并通过 `codesign --verify --deep --strict`。
3. **核验内外层 entitlements 边界**：
   ```bash
   codesign -d --entitlements :- src/desktop/tauri/target/release/bundle/macos/Fuyu.app/Contents/PlugIns/FuyuWidgets.appex
   codesign -d --entitlements :- src/desktop/tauri/target/release/bundle/macos/Fuyu.app
   codesign --verify --deep --strict src/desktop/tauri/target/release/bundle/macos/Fuyu.app
   ```
   确认 `.appex` 含 `com.apple.security.app-sandbox = true` 与 `<TEAM_ID>.com.tixxin.fuyu.widgets`，外层 `Fuyu.app` **不含** `app-sandbox` 且含同一 `application-groups`。
4. **打包 DMG、公证与装订票据（Notarize & Staple）**：
   ```bash
   hdiutil create -volname "Fuyu" -srcfolder src/desktop/tauri/target/release/bundle/macos/Fuyu.app -ov -format UDZO /tmp/Fuyu-widgetkit-poc.dmg
   codesign --force --sign "$APPLE_SIGNING_IDENTITY" --timestamp /tmp/Fuyu-widgetkit-poc.dmg
   xcrun notarytool submit /tmp/Fuyu-widgetkit-poc.dmg --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait
   xcrun stapler staple /tmp/Fuyu-widgetkit-poc.dmg
   ```
5. **执行 E125.18 的真机桌面闭环重点实测**：
   - 将公证后的 `Fuyu.app` 拷入 `/Applications/Fuyu.app` 并启动一次（向 `pluginkit` 注册 `FuyuWidgets.appex`），开启 `@fuyu/weather` 并配置城市；
   - 桌面右键「编辑小组件」搜索「浮屿卡片」，添加小/中/大尺寸并在动态列表中选择「天气 · <城市>」，验证真实 App Group 容器下的快照与当地时区时间线显示；
   - 验证运行态点击「刷新」按钮经 Darwin 通知回刷；
   - **重点核查退出态唤醒**：退出浮屿后点击小组件「刷新」，确认沙盒 `AppIntent` 内 `NSWorkspace.shared.open` 能否在 macOS 15+ 稳定拉起主程序并经 `.widget-secret` + `requests/<reqId>.json` 校验执行刷新（记录唤醒延迟；若系统沙盒拦截 `NSWorkspace.shared.open`，评估切换 `OpenURLIntent` / `openAppWhenRun`）；
   - 升一个小版本号重编重签覆盖 `/Applications/Fuyu.app`，确认桌面已添加小组件不变灰占位；
   - 卸载 `@fuyu/weather` 插件，确认桌面卡片切换为「已移除」占位且孤儿图片已清理；
   - 用 `footprint` / 活动监视器记录 `FuyuWidgets` 进程峰值内存，将结论写入 `docs/investigations/plugins/` 实测报告。

## 五、E125.18 验收通过后接入正式发版流程的改动点

待 E125.18 真机公证验收通过、决定随正式版默认出包时，再在受保护发布脚本中按「构建 appex → `tauri build --bundles app`（叠加 `tauri.widgets-macos.conf.json`）→ `widgetkit-extension.mjs sign` 由内向外分层重签 → 打 `.dmg` 与 `.app.tar.gz` → `notarytool` 公证与 `stapler`」顺序接入 `scripts/release/mac-local.mjs`、`scripts/release/mac-build.mjs` 与 `.github/workflows/release-macos.yml`。
