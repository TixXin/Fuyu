# 手机 App 上架材料（E113.19.12）

本目录存放浮屿手机 App（`src/mobile`，包名 `com.tixxin.fuyu.mobile`）面向 App Store、TestFlight 与 Android 商店（Google Play / GitHub Releases 独立安装包）的上架文案、隐私合规依据、维护者操作手册、出包清单与更新方案。

总上线计划见 [docs/architecture/mobile-app-launch-plan.md](../../architecture/mobile-app-launch-plan.md)，账号与资质调研见 [docs/research/platform/mobile-app-accounts-and-costs.md](../../research/platform/mobile-app-accounts-and-costs.md)。

## 文档清单

| 文件 | 内容 |
|---|---|
| [owner-steps.md](owner-steps.md) | 维护者本人按先后顺序执行的一站式操作手册（苹果 `.p8`、Firebase、App Store Connect、隐私问卷勾选、出口合规双选项、TestFlight 测试员、Android 签名库建库与备份、Google Play 可选步骤与敏感信息红线） |
| [store-listing.md](store-listing.md) | App Store / Google Play 中英文商店文案（含逐项字数核对）、用户协议（EULA）依据、审核备注（中英文离线演示路线，已对照源码核实） |
| [privacy-and-compliance.md](privacy-and-compliance.md) | App Store 隐私问卷（与 `app.config.ts` `NSPrivacyCollectedDataTypes` 对齐）、Google Play 数据安全表（逐条附代码依据）、加密出口合规事实与两种选项 |
| [build-and-release-checklist.md](build-and-release-checklist.md) | TestFlight 与 Android 正式签名出包命令（`scripts/mobile/ios-release.mjs --app-store`、`android-release.mjs`）及产物自动校验清单 |
| [hosted-relay-checklist.md](hosted-relay-checklist.md) | 官方托管中继与推送网关的服务器、域名、密钥、部署、监控与正式开放清单 |
| [in-app-update-plan.md](in-app-update-plan.md) | 手机端更新方案与实现说明（已实现：iOS 仅走商店；Android 非 Google Play 安装在设置 › 关于提供手动「检查更新」并跳转 GitHub 下载页） |

## 关联页面与脚本

- **隐私政策页源码**：`src/website/privacy/index.html`、`src/website/src/components/PrivacyPage.tsx`、`src/website/src/data/privacyZh.ts`、`src/website/src/data/privacyEn.ts`（构建输出 `src/website/dist/privacy/index.html`，对应线上地址 `https://fuyu.ing/privacy`，解决走查 L-46）。
- **App 内引用与隐私清单**：`src/mobile/src/ui/settings/aboutLinks.ts`、`src/mobile/app.config.ts`（单一版本源 `release` + `NSPrivacyCollectedDataTypes`）。
- **出包脚本与测试**：`scripts/mobile/release-lib.mjs`、`scripts/mobile/ios-release.mjs`、`scripts/mobile/android-release.mjs`、`scripts/mobile/android-release.ps1`、`tests/unit/mobile/mobile-release-scripts.test.mjs`。

## 待后续补齐（未在本批完成）

1. 线上部署 `src/website/dist/` 使 `https://fuyu.ing/privacy` 公开可访问（HTTP 200）。
2. 真机 / 模拟器正式商店截图（中英文、iPhone 6.9" / 6.7" / 6.5"；首版 `supportsTablet: false`，iPad 以 iPhone 兼容方式运行，无需 iPad 截图）。
3. 决议 `NSFaceIDUsageDescription` 与 `expo-local-authentication`：接通审批前 Face ID 验证，或在提交审核前从 `app.config.ts` 移除未调用的声明。
4. 待 E113.19.7 与真机定稿后，由维护者按 [owner-steps.md](owner-steps.md) 完成真实 TestFlight IPA 与正式签名 Android APK/AAB 出包与提审。
