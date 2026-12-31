# 手机 App 更新方案（E113.19.12）

> 状态：**已实现**（2026-12-13）。
> 实现代码：`src/mobile/src/core/androidUpdate.ts`、`src/mobile/src/ui/settings/UpdateCheckRow.tsx`、`src/mobile/app/(tabs)/settings.tsx`、`src/mobile/src/i18n/update{Zh,En}.ts`；单测：`tests/unit/mobile/mobile-android-update.test.mjs`。

## 一、总原则

| 渠道 | 更新方式 | 说明 |
|---|---|---|
| **iOS（App Store / TestFlight）** | **只走苹果商店更新** | App Store 审核指南 2.5.2 禁止应用内自下载/自更新二进制代码，且 App Store 与 TestFlight 自带自动更新；iOS 端不放「检查更新」按钮，避免误导或触发审核拒绝。 |
| **Android（Google Play 安装）** | **走 Google Play 更新** | 由 Google Play 自动更新；首版无需引入 Play In-App Updates SDK。 |
| **Android（GitHub Releases 直接下载 APK）** | **设置页手动「检查更新」→ 跳浏览器打开 GitHub Release 页** | 最省事、最安全，不申请敏感安装权限，不后台静默联网，不破坏 Google Play 审核合规。 |

---

## 二、为什么不做 App 内下载与静默安装

1. **避免 `REQUEST_INSTALL_PACKAGES` 高危权限**：Android 若要在 App 内下载 APK 并拉起安装器，必须在清单中声明 `REQUEST_INSTALL_PACKAGES`。Google Play 对该权限执行严格审核，工具类 App 极易被直接拒审，必须拆成 Play 渠道包与 GitHub 渠道包两套构建，维护成本高。
2. **避免额外攻击面与校验风险**：由系统浏览器从官方 HTTPS 仓库页（`https://github.com/TixXin/fuyu/releases`）下载并交给系统安装器校验与确认，且系统会强制验证新 APK 的发布签名证书与已安装版本一致（签名不匹配会被 Android 拒绝覆盖安装）。
3. **坚持隐私优先**：不在 App 启动时自动轮询 GitHub API，只在用户主动点「检查更新」时发起只读 HTTPS GET 请求，不携带任何设备 ID 或用户信息（GitHub 可按常规看到请求方 IP，已在隐私政策页注明）。

---

## 三、Android 手动检查更新实现细节

### 1. 发布标签与产物命名约定

桌面端发布使用 `v0.3.x` 标签；手机端建议采用独立前缀，避免与桌面端 Release 混在一起：

- **GitHub Release Tag**：`mobile-v<语义化版本>`（例如 `mobile-v0.1.0`、`mobile-v0.1.1`）。
- **附件命名**：
  - `fuyu-mobile-v0.1.0-release.apk`（正式签名，含 `armeabi-v7a` + `arm64-v8a`）
  - `fuyu-mobile-v0.1.0-SHA256SUMS.txt`（供高级用户核对校验和）

### 2. 手机端交互（仅 Android 展示）

1. **入口位置与可见性**：`设置 › 关于 › 检查更新`（`src/mobile/app/(tabs)/settings.tsx` 引入 `UpdateCheckRow.tsx`）。仅当 `Platform.OS === "android"` 且安装来源不是 Google Play（`com.android.vending`）时显示；拿不到安装来源时默认显示。iOS 与 Web 端完全不渲染。演示模式下展示「演示里不能用」且不发起任何网络请求。
2. **请求地址**（仅用户点击后触发，超时 8 秒，只带 `Accept: application/vnd.github+json` 头，不带任何用户信息）：
   - 先读 `https://api.github.com/repos/TixXin/fuyu/git/matching-refs/tags/mobile-v`，只有手机端标签，桌面端发多少版都不影响。只认正式版 `mobile-v<major>.<minor>.<patch>`。
   - 有比本机新的标签时，再读 `releases/tags/<标签>`（从高到低最多 3 个），跳过没有发布说明、草稿和预发布，`html_url` 要过白名单。没有更新的标签就只发这一个请求。
   - **0.1.0 的这个按钮查不到任何更新**：仓库现在叫 `TixXin/Fuyu`，0.1.0 按小写 `fuyu` 区分大小写比对链接，每条发布都被丢掉。0.1.0 的安卓用户得从官网或 GitHub 得知新版。
3. **版本比较**：
   - 全部逻辑抽为纯函数（`src/mobile/src/core/androidUpdate.ts`），与本地 `Constants.expoConfig.version`（即 `src/mobile/app.config.ts` 中的 `release.version`）按 SemVer 2.0.0 规则比较。
4. **界面反馈（中英文双语）**：
   - **已是最新**：提示「当前已是最新版本 v0.1.0」/ `"You're on the latest version (v0.1.0)"`。
   - **发现新版本**：展示新版本号、简要更新说明，并提供「前往 GitHub 下载」按钮（调用 `Linking.openURL` 在系统浏览器打开该 Release 的 `html_url`；**严格校验 URL 协议为 `https:`、主机为 `github.com`、无端口/认证信息、无路径穿越且路径严格为 `/TixXin/fuyu/releases` 或其子路径**）。
   - **网络失败 / 限流（HTTP 403 / 429）**：给出明确错误说明，并提供「打开下载页」（直接跳 `https://github.com/TixXin/fuyu/releases`）。

### 3. 安全与合规核对清单（已逐条验收）

- [x] iOS 端完全不显示「检查更新」入口，也不引入任何自动更新检查代码。
- [x] Android 仅在非 Google Play 安装（或拿不到安装来源）时显示；Google Play 安装不显示。
- [x] Android 清单**未新增** `REQUEST_INSTALL_PACKAGES` 权限，也未新增任何 npm / Expo 依赖。
- [x] 绝不在启动时自动请求 GitHub API，只在用户点击时发起一次不带用户信息的只读请求；演示模式下禁用且不联网。
- [x] 只允许打开 `https://github.com/TixXin/fuyu/releases/...` 白名单链接。
- [x] 已在双语隐私政策（`https://fuyu.tix.xin/privacy`）中注明点击「检查更新」时会向 GitHub 发一次请求、GitHub 能看到 IP。
- [x] 纯函数单测覆盖预发布、乱七八糟标签、网络失败、超时、HTTP 403/429 限流与链接白名单校验（`tests/unit/mobile/mobile-android-update.test.mjs`）。
