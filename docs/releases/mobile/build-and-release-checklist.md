# 手机 App 出包流程与脚本缺口清单（TestFlight / Android 正式签名）

> 适用对象：浮屿手机 App（`src/mobile`，包名 / Bundle ID：`com.tixxin.fuyu.mobile`，iOS 通知服务扩展：`com.tixxin.fuyu.mobile.notify`）。
> 安全红线：任何签名证书（`.p12` / `.cer`）、推送密钥（`.p8`）、App Store Connect API Key、Android 签名库（`.jks` / `.keystore`）、口令、`google-services.json` 均**严禁提交进仓库**，也不得贴进对话或文档。
> 网页点击与账号准备步骤见 [owner-steps.md](owner-steps.md)；官方托管中继部署见 [hosted-relay-checklist.md](hosted-relay-checklist.md)。

---

## 一、iOS TestFlight 出包与提交全流程（仅限 macOS + Xcode）

标有 **【需用户本人操作】** 的步骤涉及实名开发者账号、签名凭据或 App Store Connect 网页点击，不能由自动化代理代替。

### 阶段 A：首次上架前的一次性账号与标识符配置

1. **（已完成，2026-12-11）付费 Apple Developer Program 会员已生效**，Xcode 已登录该账户，真机包能自动签名。
2. **App ID 由 Xcode 自动登记，不用手动建**（出包脚本带 `-allowProvisioningUpdates`）：
   - 主 App：`com.tixxin.fuyu.mobile` — **已登记**，推送能力已开（共享钥匙串组 `$(AppIdentifierPrefix)com.tixxin.fuyu.mobile.shared`）。
   - 通知服务扩展：`com.tixxin.fuyu.mobile.notify` — 真机包现在用团队通配描述文件签名；第一次出商店包时由 Xcode 登记，**还没实际跑过**（同一共享钥匙串组 `$(AppIdentifierPrefix)com.tixxin.fuyu.mobile.shared`）。
3. **【需用户本人操作】准备密钥**（发布证书由 Xcode 自动管理）：
   - **Apple Distribution** 证书：脚本用 Automatic Signing，归档导出时自动处理；报证书错误时再到 Xcode → Accounts → Manage Certificates 查看。
   - 若启用远程锁屏推送：在 Apple Developer → Keys 创建 APNs 密钥（`.p8`，勾选 Apple Push Notifications service），记下 Key ID 与 Team ID，将 `.p8` 部署到推送网关环境变量（仅可下载一次）。
   - 若希望命令行自动上传 TestFlight：在 App Store Connect → Users and Access → Integrations → App Store Connect API 创建一把 API Key（`.p8`，角色 App Manager），记下 Issuer ID 与 Key ID 存在本机安全目录。
4. **【需用户本人操作】在 App Store Connect 创建 App 记录**：
   - 平台：iOS；主语言：简体中文或英文；Bundle ID 选 `com.tixxin.fuyu.mobile`；SKU 填 `fuyu-mobile`（任意唯一标识）。
   - 填入隐私政策网址 `https://fuyu.tix.xin/privacy`（须先部署官网并确认返回 HTTP 200）、支持网址 `https://github.com/TixXin/fuyu/issues`、商店文案（见 [store-listing.md](store-listing.md)）。

### 阶段 B：出包前代码与配置核对

5. **核对版本号与构建号**：
   - `src/mobile/app.config.ts` 中 `version` 为展示版本号（如 `0.1.0`）；**每次上传 TestFlight 必须递增 iOS `buildNumber`（`CFBundleVersion`）**，且主 App 与扩展 `FuyuNotify.appex` 的 `CFBundleShortVersionString` 和 `CFBundleVersion` **必须完全一致**，否则苹果校验会直接拒收。
6. **核对送审阻塞项**：
   - 确认 `https://fuyu.tix.xin/privacy` 在公网可正常打开（中英文均可切换）。
   - 确认 `src/mobile/app.config.ts` 中的 `ios.supportsTablet` 保持 `false` 且 `orientation: "portrait"`（首版仅面向 iPhone，iPad 上以 iPhone 兼容方式运行，无需 iPad 截图；出包脚本会自动核对 `UIDeviceFamily` 不含 iPad）。
   - `NSFaceIDUsageDescription` / `expo-local-authentication`：已接通（设置里可选打开「批准前用面容 ID / 指纹确认」，代码在 `src/mobile/src/core/biometricAuth.ts`），权限说明和实际用途一致；真机面容 ID 还没测。
   - 确认 `src/mobile/src/ui/settings/licenses.generated.ts` 已随最新依赖重新生成（`node scripts/mobile/gen-licenses.mjs`）。
   - 确认通过 `pnpm heavy -- pnpm --dir src/mobile typecheck` 与移动端单测。

### 阶段 C：一条命令归档（Archive）、导出 IPA 并自动校验

7. **预演计划（不改文件、不碰钥匙串）**：
   ```zsh
   node scripts/mobile/ios-release.mjs --app-store --dry-run
   ```
8. **执行归档与导出**：
   ```zsh
   node scripts/mobile/ios-release.mjs --app-store
   ```
   - 脚本从单一版本源 `src/mobile/app.config.ts` 读取 `version` 与 `iosBuildNumber`（默认自动 `+1`，可用 `--no-bump` 或 `--build-number <整数>` 控制）。
   - 自动完成 `expo prebuild --platform ios --clean` → `xcodebuild archive`（同步主 App 与 `FuyuNotify.appex` 的 `MARKETING_VERSION` / `CURRENT_PROJECT_VERSION`）→ 临时 `ExportOptions.plist`（`method=app-store-connect`）导出 `.ipa`。
   - 自动校验导出产物：Apple Distribution 发布证书、共享钥匙串访问组、设备族（`UIDeviceFamily` 仅 iPhone，与 `supportsTablet: false` 一致）、`main.jsbundle`、`FuyuNotify.appex` 版本一致、`PrivacyInfo.xcprivacy`（含 `NSPrivacyTracking=false` 与 `NSPrivacyCollectedDataTypeDeviceID`）、全部权限说明、无开发菜单（`EXDevLauncher` 等）、无 `.p8`/密钥文件、无本地或内网地址。
9. **【需用户本人操作】上传 IPA 至 App Store Connect**：
   - 脚本**默认不上传**，也不读取或保存任何口令。
   - 手动打开 Xcode → Window → Organizer 选中 Archive 点 **Distribute App → App Store Connect → Upload**，或用官方 **Apple Transporter** 上传 `.ipa`（也可显式传 `--upload` 让脚本调用 Transporter 打开导出包，由用户本机 Apple ID 登录态点击交付）。

### 阶段 D：App Store Connect 内测与提审

12. **【需用户本人操作】等待构建处理完成（约 5–20 分钟）**，在 App Store Connect → TestFlight 中点开该构建：
    - 回答 **Export Compliance（加密出口合规）**（两种选项与依据见 [privacy-and-compliance.md](privacy-and-compliance.md) 第四节）。
    - 填写 **What to Test（测试内容）**（可直接粘贴 [store-listing.md](store-listing.md) 的演示模式步骤）。
    - 加入内部测试组（无需苹果复审，立即可在真机 TestFlight 安装验锁屏 APNs 生产环境推送）或外部测试组（首次需通过 TestFlight Beta Review）。
13. **【需用户本人操作】提交 App Store 正式审核**：
    - 填写 App Privacy 隐私问卷（见 [privacy-and-compliance.md](privacy-and-compliance.md) 第二节）。
    - 上传 iPhone 各尺寸商店截图（首版 `supportsTablet: false`，无需 iPad 截图）、确认价格为免费、确认上架地区（按已定路线，App 备案下来前先勾选除中国大陆以外的地区）。
    - 取消勾选「Sign-in required」，将 [store-listing.md](store-listing.md) 第五节的英文审核备注粘贴进 App Review Information → Notes，点击 **Submit for Review**。

---

## 二、Android 正式签名出包全流程（AAB 给 Google Play / APK 给直接分发）

### 阶段 A：首次一次性创建与保管正式签名密钥

1. **【需用户本人操作】生成正式发布 Keystore（只生成一次，丢失无法更新同一包名应用）**：
   ```bash
   keytool -genkeypair -v -storetype PKCS12 \
     -keystore fuyu-mobile-upload.keystore \
     -alias fuyu-mobile \
     -keyalg RSA -keysize 2048 -validity 10000
   ```
   - 将 `.keystore` 文件、Keystore 密码、Alias 与 Key 密码**离线加密备份至本人密码管理器**（至少两份异地备份）；**严禁放进仓库目录或上传网盘明文**。
   - 记录证书 SHA-256 指纹（后续 Google Play App Signing、Firebase FCM `google-services.json` 与国内 App 备案均会用到）：
     ```bash
     keytool -list -v -keystore fuyu-mobile-upload.keystore -alias fuyu-mobile
     ```
2. **【需用户本人操作】可选：准备 Firebase `google-services.json`（仅启用 FCM 推送时需要）**：
   - 在 Firebase Console 创建/打开项目，添加 Android 应用 `com.tixxin.fuyu.mobile` 并填入上一步的发布证书 SHA-256（若走 Google Play App Signing，需在 Play Console 生效后把 Google 托管的应用签名 SHA-256 也补进 Firebase）。
   - 下载 `google-services.json` 存放在仓库外的安全路径，构建时通过环境变量 `FUYU_GOOGLE_SERVICES_FILE=/绝对路径/google-services.json` 传入（`src/mobile/app.config.ts:67` 已支持读取该环境变量）。

### 阶段 B：出包前核对

3. **递增版本号**：
   - 核对 `version`（对应 Android `versionName`）与递增的整数 `android.versionCode`（每次上传 Google Play 必须严格大于上次）。
4. **确认目标 CPU 架构（ABI）**：
   - 正式包必须包含真机架构 **`arm64-v8a`**（建议 `armeabi-v7a,arm64-v8a`），**绝不能**沿用开发脚本里仅供模拟器的 `x86_64`。
5. **配置 Gradle Release 签名（不写死在仓库里）**：
   - 在 `android/app/build.gradle` 的 `signingConfigs.release` 中只从环境变量或被 `.gitignore` 忽略的本机 `keystore.properties` 读取 `storeFile` / `storePassword` / `keyAlias` / `keyPassword`，并将 `buildTypes.release.signingConfig` 指向 `signingConfigs.release`（而非默认的 `signingConfigs.debug`）。

### 阶段 C：一条命令构建正式签名 APK 与 AAB 并校验

6. **预演计划（不改文件、不签名、不构建）**：
   ```bash
   node scripts/mobile/android-release.mjs --dry-run
   ```
7. **在 winrel（Windows）的终端里设置签名环境变量并执行正式构建**，加 `--local`，或在交互终端按隐蔽提示输入口令。签名库文件也要放在 winrel 上（仓库外）。**从 Mac 出不了**：经 `pnpm heavy` 转 winrel 时签名库路径和口令不会带过去（口令也不该经任务队列传），winrel 也读不到 Mac 上的签名库（2026-12-17 试跑确认）。编的是已推到 `origin/main` 的代码：
   ```bash
   FUYU_ANDROID_KEYSTORE_PATH=/路径/fuyu-mobile-upload.keystore \
   FUYU_ANDROID_KEY_ALIAS=fuyu-mobile \
   FUYU_ANDROID_KEYSTORE_PASSWORD=<签名库口令> \
   FUYU_ANDROID_KEY_PASSWORD=<密钥口令> \
   node scripts/mobile/android-release.mjs --local
   ```
   2026-12-17 用一次性的试验签名库在 winrel 上把 `android-release.ps1` 真跑了一遍（跑完签名库即删）：APK 用指定证书签名、`targetSdkVersion` 36、含 `arm64-v8a`、非调试。途中修了三处：签名注入脚本带 BOM 导致 Gradle 读不了、旧的稀疏克隆缺 `packages/jellyfish-pixel`、正式签名被工程自己的调试签名盖掉。最后停在内网地址扫描（JS 包里的自检地址，已在 `dca964f2e` 改掉，推到 `origin/main` 后再跑一次确认）。
   - 缺任一签名变量且非交互终端时立即停止并打印 `keytool -genkeypair` 建库命令，绝不静默回退到 Debug 签名。
   - 从 `src/mobile/app.config.ts` 读取 `version` 与 `androidVersionCode`（默认自动 `+1`，可加 `--no-bump` / `--version-code <整数>`）。
   - 默认同时构建 `assembleRelease`（APK）与 `bundleRelease`（AAB），目标 ABI 默认为 `armeabi-v7a,arm64-v8a`（可用 `--format apk|aab` 单编一种）。
   - 经临时 Gradle `--init-script` 注入签名配置并显式启用 V1 + V2 + V3 签名（`enableV1Signing` / `enableV2Signing` / `enableV3Signing`，兼容国产 ROM 如 vivo OriginOS / FuntouchOS 安装器证书校验），在 `finally` 中立即删除临时脚本，不修改仓库里的任何文件。
8. **脚本自动执行的产物校验**：
   - `apksigner verify --min-sdk-version 21 --verbose --print-certs`（传 `--min-sdk-version 21` 避免 `apksigner` 因包内 `minSdkVersion=24` 跳过 V1 校验）与 `jarsigner -verify -certs` 校验正式签名：强制确认 APK 同时通过 V1（JAR）+ V2 + V3 签名且拦截 `CN=Android Debug` 证书，并运行 `zipalign -c -P 16 4` 确认 16 KB 对齐。
   - `aapt2 dump badging` 与 `aapt2 dump xmltree` 校验 `arm64-v8a` + `armeabi-v7a` 双架构、`targetSdkVersion >= 35`、`application-debuggable` 与 `android:testOnly=true` 均不存在，并打印权限清单。
   - 遍历压缩包条目扫描，拦截缺少 `META-INF` V1 证书文件、`TestPushReceiver`、`.p8`/`.keystore`/`.jks`/`fcm.json`/`.env` 等密钥文件（允许 `google-services.json`）以及内网/本地地址。
   - 在真机实装 Release APK，确认冷启动正常、演示模式可用、不尝试连开发机 Metro。

### 阶段 D：Google Play Console 上架与封闭测试

9. **【需用户本人操作】在 Google Play Console 创建应用并开启 Play App Signing**：
   - 首次上传 AAB 时启用 Google Play App Signing（你的本地 keystore 作为 Upload Key，Google 保管实际分发签名密钥）。
   - 若使用了 FCM，将 Play Console → Setup → App signing 中的 **App signing key certificate SHA-256** 补填到 Firebase 项目设置里。
10. **【需用户本人操作】填写商店信息与合规表单**：
    - 填写中英文商店文案（见 [store-listing.md](store-listing.md)）、隐私政策网址 `https://fuyu.tix.xin/privacy`。
    - 填写 Data Safety 数据安全表与前台服务权限说明（见 [privacy-and-compliance.md](privacy-and-compliance.md) 第三节）。
    - 个人账号须先在 **Closed testing（封闭测试）** 轨道邀请至少 12 名测试者连续测试满 14 天后，再申请开放 Production（正式版）发布（详见 [mobile-app-accounts-and-costs.md](../../research/platform/mobile-app-accounts-and-costs.md)）。

### 阶段 E：发版后同步下载入口与文档（必做）

11. **GitHub Releases 发布 Android 正式包**：
    - 创建 `mobile-v<版本>` Release 时**必须**加 `--latest=false`（否则会覆盖桌面端 `releases/latest` 备用更新源），并附带 `SHA256SUMS.txt` 与正式签名 APK。
12. **同步更新仓库内全部 README 与安装文档**：
    - 更新根目录 `README.md` 与全部 9 份多语言 `docs/readme/README.{de,en,es,fr,ja,ko,pt-BR,ru,zh-TW}.md` 中的 Android 下载链接（顶部下载按钮、`12 · 手机 App`、上手/快速开始共 3 处）与手机 App 功能简介；
    - 同步核对 `docs/features/mobile-app-devices.md` 开头的版本号、下载链接与所需「手机远控」插件最低版本。
13. **同步官网与上线状态记录**：
    - 同步更新官网（`fuyu-desktop` 仓库）下载区 APK 链接并完成服务器文件替换与部署；
    - 更新 [launch-status.md](launch-status.md)，记录本次发布的版本号、构建号、基准提交与包体 SHA-256。

---

## 三、`scripts/mobile/` 脚本能力总览与剩余事项

### 1. 现有脚本总览

| 脚本文件 | 用途 | 状态 |
|---|---|---|
| `scripts/mobile/release-lib.mjs` | 单一版本源读写与构建号递增、ExportOptions 生成、iOS/Android 产物校验、密钥文件与内网地址扫描、Android 签名环境变量核查 | 已就绪（含单测 `tests/unit/mobile/mobile-release-scripts.test.mjs`） |
| `scripts/mobile/ios-release.mjs` | 本地真机/模拟器 Release 包，以及 `--app-store` 一条命令归档 + 导出 `.ipa` + 全套产物检查 + `--dry-run` + 可选 `--upload` | 已就绪（`--dry-run` 已验；实机归档待账号与证书就位后由维护者执行） |
| `scripts/mobile/android-release.mjs` & `android-release.ps1` | 一条命令编正式签名 APK + AAB（默认走 `pnpm heavy` 到 winrel）、`--dry-run`、交互/环境变量读签名、自动校验 64 位/targetSdk/非调试/签名/无泄露 | 已就绪（`--dry-run` 与单测已验；实签包待用户创建 keystore 后执行） |
| `scripts/mobile/android-build.ps1` & `android-emulator.ps1` | Windows 安卓模拟器 Debug 调试构建与模拟器启停 | 仅开发测试用 |
| `scripts/mobile/fake-desktop.mjs` & `fake-desktop/` | 本机假电脑测试桩 | 仅开发测试与走查用 |
| `scripts/mobile/gen-licenses.mjs` | 生成手机端开源许可表 `licenses.generated.ts` | 出包前运行一次确保与依赖一致 |
| `scripts/mobile/push-swift-check.mjs` | Mac 本机核对 iOS 通知扩展 Swift 解密向量 | 仅加密自检用 |

### 2. 仍待后续补齐的可选项

| 优先级 | 事项 | 说明 |
|---|---|---|
| **P1** | **上架前联网自检脚本（`release-preflight.mjs`）** | 可选补一条命令自动检查 `https://fuyu.tix.xin/privacy` 返回 200、`licenses.generated.ts` 无差异、`NSFaceIDUsageDescription` 与 `supportsTablet === false` 状态。 |
| **P2** | **EAS 配置（`src/mobile/eas.json`）** | 仅当未来改用 Expo 云构建替代本机 Xcode / winrel Gradle 时再补。 |
