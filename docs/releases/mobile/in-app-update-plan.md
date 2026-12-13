# 手机 App 更新方案（E113.19.12）

> 本文只定方案，**本次不写应用内更新代码**；等首个正式版上线后再按本文接入。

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
3. **坚持隐私优先**：不在 App 启动时自动轮询 GitHub API，只在用户主动点「检查更新」时发起一次只读 HTTPS GET 请求，不携带任何设备 ID 或用户信息，不新增隐私收集项。

---

## 三、Android 手动检查更新流程设计（后续实现参考）

### 1. 发布标签与产物命名约定

桌面端发布使用 `v0.3.x` 标签；手机端建议采用独立前缀，避免与桌面端 Release 混在一起：

- **GitHub Release Tag**：`mobile-v<语义化版本>`（例如 `mobile-v0.1.0`、`mobile-v0.1.1`）。
- **附件命名**：
  - `fuyu-mobile-v0.1.0-release.apk`（正式签名，含 `armeabi-v7a` + `arm64-v8a`）
  - `fuyu-mobile-v0.1.0-SHA256SUMS.txt`（供高级用户核对校验和）

### 2. 手机端交互（仅 Android 展示）

1. **入口位置**：`设置 › 关于 › 检查更新`（`src/mobile/app/(tabs)/settings.tsx`，仅 `Platform.OS === "android"` 显示，演示模式下禁用提示连网后可用）。
2. **请求地址**（仅用户点击后触发，超时 8 秒）：
   - 读取 `https://api.github.com/repos/TixXin/fuyu/releases?per_page=10`（或官网同步镜像 `https://fuyu.ing/data/mobile-latest.json` 作为国内可达兜底，均不含任何用户参数）。
   - 筛选第一个 `draft === false && prerelease === false` 且 `tag_name` 以 `mobile-v` 开头的发布。
3. **版本比较**：
   - 将发布标签去掉 `mobile-v` 后，与本地 `Constants.expoConfig.version`（即 `src/mobile/app.config.ts` 中的 `release.version`）做标准三段 SemVer 比较。
4. **界面反馈（中英文双语）**：
   - **已是最新**：提示「当前已是最新版本 v0.1.0」/ `"You're on the latest version (v0.1.0)"`。
   - **发现新版本**：展示新版本号、简要更新说明，并提供「前往 GitHub 下载」按钮（调用 `Linking.openURL` 在系统浏览器打开该 Release 的 `html_url`；**必须校验 URL 主机严格为 `github.com` 且路径以 `/TixXin/fuyu/releases/` 开头**，防止意外跳转）。
   - **网络失败 / 限流**：给出明确错误说明，并提供「手动打开下载页」（直接跳 `https://github.com/TixXin/fuyu/releases`）与「重试」。

### 3. 安全与合规核对清单（未来接入代码时逐条验）

- [ ] iOS 端完全不显示「检查更新」入口，也不引入任何自动更新检查代码。
- [ ] Android 清单**不新增** `REQUEST_INSTALL_PACKAGES` 权限。
- [ ] 绝不在启动时自动请求 GitHub API，只在用户点击时发起请求。
- [ ] 只允许打开 `https://github.com/TixXin/fuyu/releases/...` 白名单链接。
- [ ] 更新说明直接复用 [store-listing.md](store-listing.md) 里的简明中英文变更摘要。
