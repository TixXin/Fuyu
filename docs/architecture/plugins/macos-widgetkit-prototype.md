---
status: active
last_reviewed: 2026-12-20
---

# macOS WidgetKit 原型架构、打包签名顺序与 E125.18 接入清单

> 对应任务：[E125.17](../../tasks/0-archive/E/E125.17.md)（#2228，开发原型与构建集成）与下游真机签名验收任务 [E125.18](../../tasks/E/E125.18.md)（#2229，`needs: user`）。依据 [极简主体改造计划](../micro-shell-plan.md) 阶段 2.6 与调研 [micro-shell-and-foundation-plugins.md](../../research/plugin/micro-shell-and-foundation-plugins.md) 4.6 节。

## 一、架构与数据流

macOS WidgetKit 不允许在扩展中运行 WebView 或在渲染时常驻自定义进程，且扩展种类在编译期固定。浮屿采用「单一通用 SwiftUI 扩展 `FuyuWidgets.appex` + 主程序 `fuyu-view/v1` 快照桥」双轨架构：

1. **协议与清单（`@fuyu/plugin-view` & `@fuyu/plugin-manifest`）**：
   - `VIEW_SURFACES` 新增 `"macos-widget"` 表面：支持 `metric`、`list`、`controls`、`stack` 四类块；交互控件仅 `button` 与 `toggle`（`slider`、`form`、`detail`、`grid`、`confirm`、`shortcut` 沿用统一能力降级管线自动收敛并记录透明告警）；列表按 `small` / `medium` / `large` 三档尺寸分别限制 3 / 4 / 10 条；`ViewDocument` 支持可选 `timeline` 字段（最多 24 帧未来时间戳画面，每帧独立执行能力裁剪）。
   - 插件在 `package.json` 声明 `fuyu.surfaces: ["macos-widget"]`，通过 L0 主体服务 `macos-widgets/v1`（`setView` / `removeView` / `clear`）提交 `fuyu-view/v1` 视图文档。`@fuyu/weather`（1.10.0+）已接入主城市实时天气、逐小时 `timeline` 与 `refresh` 动作。
2. **主程序快照桥（`crates/fuyu-kernel/src/plugin_kernel/macos_widgets.rs` & `src/macos/widgetkit.rs`）**：
   - 宿主扩展 `PluginMacosWidgets` 校验插件的 `fuyu.surfaces` 声明、`fuyu-view/v1` 结构及 `fuyu.commands` 命令归属后，生成 `small` / `medium` / `large` 三档变体发往 Rust `pluginKernel.macosWidgetSetView`。
   - Rust 侧对 `data:image/*`（及宿主内联的包内相对光栅图标）先校验最大像素尺寸防解压炸弹，再预缩放至 ≤ 128×128 PNG 落盘到 `<shared_dir>/images/<sha256_32>.png`，同时剥离未内联的外部远程图标 URL，避免 WidgetKit 扩展解码大图或发起外网请求。
   - 原子写出 `<shared_dir>/index.json`（供 `EntityQuery.suggestedEntities()` 动态选卡）与 `<shared_dir>/cards/<cardKey>.json`。
   - **5 分钟刷新合并**：`ReloadCoalescer` 合并同一张卡 5 分钟内的普通插件推送，经薄 Swift 静态库桥（`src/desktop/tauri/macos/widgetkit_bridge.swift`）调用 `WidgetCenter.shared.reloadTimelines(ofKind: "FuyuCardWidget")`；用户点击回传后的刷新与插件卸载立即触发刷新，不受 5 分钟窗口阻塞。
   - **插件卸载占位**：宿主配置变更或插件卸载后对账触发 `pluginKernel.macosWidgetReconcile`，将已卸载插件的卡片重写为 `status: "removed"`（「已移除 / Removed」占位）并撤销其全部动作绑定。
3. **点击回传与权威动作白名单**：
   - 主程序在私有数据目录 `<fuyuHome>/macos-widgets-bindings.json` 维护 `(cardKey, actionId) -> (pluginId, command, args, isToggle)` 权威绑定表。
   - **应用运行时**：用户在桌面小组件点击按钮或开关 → `FuyuWidgetActionIntent` 在 `<shared_dir>/requests/` 原子写入请求文件并发送 Darwin 通知 `com.tixxin.fuyu.widgets.action` → 主程序立即消费并删除请求文件、做有界 ID 去重与 5 分钟新鲜度校验、按私有绑定表反查已声明命令转发宿主执行。
   - **应用未运行时**：扩展检测到主程序未运行，额外通过 `NSWorkspace.shared.open` 打开 `fuyu://widget/action?card=<cardKey>&action=<actionId>&req=<reqId>[&toggle=true|false]` 拉起浮屿，经 `RunEvent::Opened` / 冷启动参数进入同一套权威绑定表反查与去重链路，外部伪造链接无法执行未在当前卡片快照上绑定的任何命令或注入任意参数。

## 二、共享目录与本地开发备用路径

macOS 非 App Store（Developer ID）分发的 App Group 标识符必须以 `<TEAM_ID>.` 开头（`<TEAM_ID>.com.tixxin.fuyu.widgets`）。主程序与 `FuyuWidgets.appex` 使用完全一致的三级目录解析优先级：

1. 环境变量 `FUYU_WIDGET_SHARED_DIR`（显式调试与自动化测试覆盖）；
2. `Info.plist` 中的 `FuyuWidgetAppGroup`（当已注入真实 `<TEAM_ID>.com.tixxin.fuyu.widgets` 且 `FileManager.default.containerURL(forSecurityApplicationGroupIdentifier:)` 可用时，使用 `<container>/fuyu-widgets/`）；
3. 本地临时签名（ad-hoc `-`）开发态备用路径：`~/Library/Application Support/com.tixxin.fuyu.widgets-dev/`。

## 三、分层签名铁律与 `scripts/macos/widgetkit-extension.mjs`

macOS 要求 WidgetKit 扩展**必须开启 App Sandbox**（`com.apple.security.app-sandbox = true`），而浮屿主程序**必须保持非沙盒**。因此在打包签名时**严禁对 `Fuyu.app` 使用 `codesign --deep` 签名**（`--deep` 会把主程序的非沙盒 entitlements 覆盖到内层 `.appex` 上，导致系统拒绝加载小组件）。

`scripts/macos/widgetkit-extension.mjs` 固化了编译与由内向外分层签名顺序：

- 编译扩展（无签名编译，不触碰钥匙串）：
  ```bash
  node scripts/macos/widgetkit-extension.mjs build [--force] [--team-id <TEAM_ID>]
  ```
  产出 `src/desktop/tauri/target/fuyu-widgets/FuyuWidgets.appex`，并由 `src/desktop/tauri/tauri.bundle-macos.conf.json` 的 `bundle.macOS.files` 映入 `Fuyu.app/Contents/PlugIns/FuyuWidgets.appex`。
- 分层嵌入与重签（先内层框架/辅助二进制 → 再 `Contents/PlugIns/FuyuWidgets.appex` 沙盒 entitlements → 最后外层 `Fuyu.app` 非沙盒 entitlements）：
  ```bash
  node scripts/macos/widgetkit-extension.mjs sign <Fuyu.app> [--identity "<Developer ID>" --team-id <TEAM_ID>]
  ```
- 校验包结构、沙盒边界与深度签名：
  ```bash
  node scripts/macos/widgetkit-extension.mjs verify <Fuyu.app>
  ```

## 四、给 E125.18（真机签名、公证与 7 步实测）的操作清单

在具备 Apple Developer ID Application 证书、10 位 Team ID 与 `notarytool` API 密钥的 Mac 真机（macOS 15+）上按序执行（也可运行 `node scripts/macos/widgetkit-extension.mjs steps` 查看）：

1. **配置签名环境变量**：
   ```bash
   export APPLE_SIGNING_IDENTITY="Developer ID Application: <你的证书名> (<TEAM_ID>)"
   export APPLE_TEAM_ID="<10位大写字母数字TEAM_ID>"
   export APPLE_API_ISSUER="<App Store Connect Issuer UUID>"
   export APPLE_API_KEY="<Key ID>"
   export APPLE_API_KEY_PATH="<AuthKey_xxx.p8 路径>"
   ```
2. **携带真实 App Group 编译并产出 `Fuyu.app`**：
   ```bash
   node scripts/macos/widgetkit-extension.mjs build --force --team-id "$APPLE_TEAM_ID"
   pnpm build:exe
   ```
   `scripts/build/build-app-macos.mjs` 会自动把 `<TEAM_ID>.com.tixxin.fuyu.widgets` 写入主程序与扩展的 `Info.plist`（`FuyuWidgetAppGroup`）及双方临时 entitlements，按「先签 `FuyuWidgets.appex`（App Sandbox + App Group）、再签 `Fuyu.app`（非沙盒 + App Group）」完成签名，并跑过 `codesign --verify --deep --strict`。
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
5. **执行 E125.18 的 7 步桌面闭环实测**：
   - 将公证后的 `Fuyu.app` 拷入 `/Applications/Fuyu.app` 并启动一次（向 `pluginkit` 注册 `FuyuWidgets.appex`），开启 `@fuyu/weather` 并配置一个城市；
   - 打开 macOS 桌面右键「编辑小组件」，搜索「浮屿卡片」，添加小/中/大尺寸并在「编辑小组件」动态列表中选择「天气 · <城市>」；
   - 验证天气快照刷新、运行中点击「刷新」按钮回刷、退出浮屿后点击「刷新」经 `fuyu://widget/action` 唤醒主程序并记录唤醒延迟；
   - 升一个小版本号重编重签覆盖 `/Applications/Fuyu.app`，确认桌面已添加小组件不变灰且继续可点；
   - 卸载 `@fuyu/weather` 插件，确认桌面卡片切换为「已移除」占位；
   - 用 `footprint` / 活动监视器记录 `FuyuWidgets` 进程峰值内存，按 [E125.18](../../tasks/E/E125.18.md) 要求将结论写入 `docs/investigations/plugins/` 下的实测报告。

## 五、推手接入受保护发布脚本说明

`scripts/release/` 与 `.github/workflows/` 属于受保护路径，E125.17 未直接改动它们。E125.18 验证通过决定随正式版发布时，推手只需在受保护脚本做以下三处薄接线：

1. **`scripts/release/mac-build.mjs`**：
   - 在 `macOverlay()` 的 `bundle` 对象中合并 `macOS: { files: { "PlugIns/FuyuWidgets.appex": "target/fuyu-widgets/FuyuWidgets.appex" } }`；
   - 在 `verifyMacResources(appDir)` 中增加调用 `verifyWidgetAppBundle(appDir)`（从 `../macos/widgetkit-extension.mjs` 导入）。
2. **`scripts/release/mac-local.mjs`**：
   - 在 `pnpm tauri build` 前调用 `buildWidgetExtension({ teamId: env.APPLE_TEAM_ID })`；
   - 在 `tauri build` 产出 `Fuyu.app` 后、打 DMG / 公证前，调用 `embedAndSignWidgetExtension(app, { identity, teamId: env.APPLE_TEAM_ID, run })`（若需要重打 DMG 或先 `--bundles app` 分层重签后再打 DMG 送 `notarizeDmg`）。
3. **`.github/workflows/release-macos.yml`**：
   - 在 `tauri build` 步骤前增加一步 `node scripts/macos/widgetkit-extension.mjs build --team-id "${{ secrets.APPLE_TEAM_ID }}"`，并在打包 `.app.tar.gz` 与 `.dmg` 前执行 `node scripts/macos/widgetkit-extension.mjs sign ... --identity "$APPLE_SIGNING_IDENTITY" --team-id "$APPLE_TEAM_ID"`。
