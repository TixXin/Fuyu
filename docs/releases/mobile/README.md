# 手机 App 上架材料（E113.19.12）

本目录存放浮屿手机 App（`src/mobile`，包名 `com.tixxin.fuyu.mobile`）面向 App Store、TestFlight 与 Android 商店（Google Play / 独立安装包）的上架文案、隐私合规填写依据与出包清单。

总上线计划见 [docs/architecture/mobile-app-launch-plan.md](../../architecture/mobile-app-launch-plan.md)，账号与资质调研见 [docs/research/platform/mobile-app-accounts-and-costs.md](../../research/platform/mobile-app-accounts-and-costs.md)。

## 文档清单

| 文件 | 内容 |
|---|---|
| [store-listing.md](store-listing.md) | App Store / Google Play 中英文商店文案（含逐项字数核对）、用户协议（EULA）依据、审核备注（中英文离线演示路线，已对照源码核实） |
| [privacy-and-compliance.md](privacy-and-compliance.md) | App Store 隐私问卷（App Privacy）填写建议、Google Play 数据安全表（Data Safety）填写建议（逐条附代码依据）、加密出口合规事实与两种选项（待维护者本人判断） |
| [build-and-release-checklist.md](build-and-release-checklist.md) | TestFlight 出包步骤、Android 正式签名出包步骤（标明需用户本人操作的环节）、现有 `scripts/mobile/` 脚本盘点与缺口清单 |

## 关联页面与链接

- **隐私政策页源码**：`src/website/privacy/index.html`、`src/website/src/components/PrivacyPage.tsx`、`src/website/src/data/privacyZh.ts`、`src/website/src/data/privacyEn.ts`（构建后输出 `src/website/dist/privacy/index.html`，对应线上地址 `https://fuyu.ing/privacy`，解决走查 L-46）。
- **App 内引用位置**：`src/mobile/src/ui/settings/aboutLinks.ts`（`PRIVACY_POLICY_URL = "https://fuyu.ing/privacy"`）。

## 待后续补齐（未在本批完成）

1. 线上部署 `src/website/dist/` 使 `https://fuyu.ing/privacy` 公开可访问（HTTP 200）。
2. 真机 / 模拟器正式商店截图（中英文、iPhone 6.9" / 6.7" / 6.5"；以及 iPad 截图或确认移除 `supportsTablet: true`）。
3. 决议 `NSFaceIDUsageDescription` 与 `expo-local-authentication`：接通审批前 Face ID 验证，或在提交审核前从 `app.config.ts` 移除未调用的声明。
4. 补齐 `scripts/mobile/` 的 TestFlight 归档/导出与 Android 正式签名脚本，并由维护者本人完成签名、合规申报与上传。
