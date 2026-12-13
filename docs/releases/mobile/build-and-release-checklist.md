# 手机 App 出包流程与脚本缺口清单（TestFlight / Android 正式签名）

> 适用对象：浮屿手机 App（`src/mobile`，包名 / Bundle ID：`com.tixxin.fuyu.mobile`，iOS 通知服务扩展：`com.tixxin.fuyu.mobile.notify`）。
> 安全红线：任何签名证书（`.p12` / `.cer`）、推送密钥（`.p8`）、App Store Connect API Key、Android 签名库（`.jks` / `.keystore`）、口令、`google-services.json` 均**严禁提交进仓库**，也不得贴进对话或文档。

---

## 一、iOS TestFlight 出包与提交全流程（仅限 macOS + Xcode）

标有 **【需用户本人操作】** 的步骤涉及实名开发者账号、签名凭据或 App Store Connect 网页点击，不能由自动化代理代替。

### 阶段 A：首次上架前的一次性账号与标识符配置

1. **【需用户本人操作】确认付费 Apple Developer Program 会员已生效**，且已在 Mac 上打开 Xcode → Settings → Accounts 登录该 Apple 账户，能看到对应 10 位 Team ID。
2. **【需用户本人操作】在 Apple Developer 后台注册两个 App ID**（Certificates, Identifiers & Profiles → Identifiers）：
   - 主 App：`com.tixxin.fuyu.mobile` — 勾选 **Push Notifications**、**Keychain Sharing**（共享组 `$(AppIdentifierPrefix)com.tixxin.fuyu.mobile.shared`）。
   - 通知服务扩展：`com.tixxin.fuyu.mobile.notify` — 勾选 **Keychain Sharing**（同一共享组 `$(AppIdentifierPrefix)com.tixxin.fuyu.mobile.shared`）。
3. **【需用户本人操作】准备发布证书与密钥**：
   - 在 Xcode → Accounts → Manage Certificates 确保存在 **Apple Distribution** 证书（或由 Xcode Automatic Signing 自动管理）。
   - 若启用远程锁屏推送：在 Apple Developer → Keys 创建 APNs 密钥（`.p8`，勾选 Apple Push Notifications service），记下 Key ID 与 Team ID，将 `.p8` 部署到推送网关环境变量（仅可下载一次）。
   - 若希望命令行自动上传 TestFlight：在 App Store Connect → Users and Access → Integrations → App Store Connect API 创建一把 API Key（`.p8`，角色 App Manager），记下 Issuer ID 与 Key ID 存在本机安全目录。
4. **【需用户本人操作】在 App Store Connect 创建 App 记录**：
   - 平台：iOS；主语言：简体中文或英文；Bundle ID 选 `com.tixxin.fuyu.mobile`；SKU 填 `fuyu-mobile`（任意唯一标识）。
   - 填入隐私政策网址 `https://fuyu.ing/privacy`（须先部署官网并确认返回 HTTP 200）、支持网址 `https://github.com/TixXin/fuyu/issues`、商店文案（见 [store-listing.md](store-listing.md)）。

### 阶段 B：出包前代码与配置核对

5. **核对版本号与构建号**：
   - `src/mobile/app.config.ts` 中 `version` 为展示版本号（如 `0.1.0`）；**每次上传 TestFlight 必须递增 iOS `buildNumber`（`CFBundleVersion`）**，且主 App 与扩展 `FuyuNotify.appex` 的 `CFBundleShortVersionString` 和 `CFBundleVersion` **必须完全一致**，否则苹果校验会直接拒收。
6. **核对送审阻塞项**：
   - 确认 `https://fuyu.ing/privacy` 在公网可正常打开（中英文均可切换）。
   - 确认 `src/mobile/app.config.ts` 中的 `supportsTablet: true`：若不提供 iPad 截图与 iPad 适配验收，提交前改为 `false`。
   - 确认 `NSFaceIDUsageDescription` / `expo-local-authentication`：当前源码未调用生物识别界面，提交审核前要么接通审批前 Face ID 确认，要么移除该插件与权限描述，避免审核以「声明了未使用的权限」退回。
   - 确认 `src/mobile/src/ui/settings/licenses.generated.ts` 已随最新依赖重新生成（`node scripts/mobile/gen-licenses.mjs`）。
   - 确认通过 `pnpm heavy -- pnpm --dir src/mobile typecheck` 与移动端单测。

### 阶段 C：本地归档（Archive）与导出 App Store IPA

7. **干净生成原生工程**（在 `src/mobile/` 下）：
   ```zsh
   LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 FUYU_APPLE_TEAM_ID=<你的TeamID> CI=1 \
     npx expo prebuild --platform ios --clean
   ```
8. **同步扩展版本号并生成 `.xcarchive`**（在 `src/mobile/ios/` 下）：
   ```zsh
   xcodebuild \
     -workspace Fuyu.xcworkspace \
     -scheme Fuyu \
     -configuration Release \
     -sdk iphoneos \
     -destination "generic/platform=iOS" \
     -archivePath build/Fuyu.xcarchive \
     -allowProvisioningUpdates \
     CODE_SIGN_STYLE=Automatic \
     DEVELOPMENT_TEAM=<你的TeamID> \
     MARKETING_VERSION=<版本号> \
     CURRENT_PROJECT_VERSION=<递增构建号> \
     archive
   ```
9. **校验归档产物完整性**：
   - 确认 `build/Fuyu.xcarchive/Products/Applications/Fuyu.app/` 内存在 `main.jsbundle`、`PlugIns/FuyuNotify.appex` 与 `PrivacyInfo.xcprivacy`。
   - 确认 `Fuyu.app/Info.plist` 与 `PlugIns/FuyuNotify.appex/Info.plist` 的 `CFBundleShortVersionString`、`CFBundleVersion` 一致。
   - 确认 `Fuyu.app` 与 `FuyuNotify.appex` 均包含 `keychain-access-groups` 中的共享组与 `aps-environment: production`（由 App Store 描述文件注入）。
10. **导出 App Store Connect IPA**：
    - 使用包含 `method = app-store-connect`、`signingStyle = automatic`、`teamID = <TeamID>` 的 `ExportOptions.plist` 执行：
      ```zsh
      xcodebuild -exportArchive \
        -archivePath build/Fuyu.xcarchive \
        -exportPath build/export \
        -exportOptionsPlist ExportOptions.plist \
        -allowProvisioningUpdates
      ```
11. **【需用户本人操作】上传 IPA 至 App Store Connect**：
    - 方式一（图形界面，最稳）：在 Xcode → Window → Organizer 选中刚才的 Archive → **Distribute App** → **App Store Connect** → **Upload**；或把导出的 `.ipa` 拖进 Apple **Transporter** App 上传。
    - 方式二（命令行）：使用本机保管的 App Store Connect API Key 运行 `xcrun altool --upload-package build/export/Fuyu.ipa --type ios --apiKey <KeyID> --apiIssuer <IssuerID> ...`。

### 阶段 D：App Store Connect 内测与提审

12. **【需用户本人操作】等待构建处理完成（约 5–20 分钟）**，在 App Store Connect → TestFlight 中点开该构建：
    - 回答 **Export Compliance（加密出口合规）**（两种选项与依据见 [privacy-and-compliance.md](privacy-and-compliance.md) 第四节）。
    - 填写 **What to Test（测试内容）**（可直接粘贴 [store-listing.md](store-listing.md) 的演示模式步骤）。
    - 加入内部测试组（无需苹果复审，立即可在真机 TestFlight 安装验锁屏 APNs 生产环境推送）或外部测试组（首次需通过 TestFlight Beta Review）。
13. **【需用户本人操作】提交 App Store 正式审核**：
    - 填写 App Privacy 隐私问卷（见 [privacy-and-compliance.md](privacy-and-compliance.md) 第二节）。
    - 上传各尺寸商店截图、确认价格为免费、确认上架地区（按已定路线，App 备案下来前先勾选除中国大陆以外的地区）。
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

### 阶段 C：构建、签名验证与产物检查

6. **干净生成原生工程**（在 `src/mobile/` 下）：
   ```bash
   pnpm install --frozen-lockfile --config.node-linker=hoisted
   CI=1 FUYU_GOOGLE_SERVICES_FILE=<可选路径> npx expo prebuild --platform android --clean --no-install
   ```
7. **构建正式包**（在 `src/mobile/android/` 下）：
   - **Google Play 必需（AAB）**：
     ```bash
     ./gradlew bundleRelease -PreactNativeArchitectures=armeabi-v7a,arm64-v8a
     ```
     产物：`app/build/outputs/bundle/release/app-release.aab`
   - **官网 / GitHub Releases / 国内商店（APK）**：
     ```bash
     ./gradlew assembleRelease -PreactNativeArchitectures=armeabi-v7a,arm64-v8a
     ```
     产物：`app/build/outputs/apk/release/app-release.apk`
8. **校验签名与包体内容**：
   - APK 校验：`apksigner verify --print-certs app/build/outputs/apk/release/app-release.apk`（确认打印出的 SHA-256 与你的正式 keystore 一致，且不是 `Android Debug` 证书）。
   - AAB 校验：`jarsigner -verify -verbose -certs app/build/outputs/bundle/release/app-release.aab`。
   - 确认正式包不包含开发调试接收器（`modules/fuyu-push/android/src/debug/AndroidManifest.xml` 仅进入 debug 变体，release 变体自动排除）。
   - 在真机或无 Metro 的环境中实装 Release APK，确认冷启动正常、演示模式可用、不会请求连接开发机 Metro。

### 阶段 D：Google Play Console 上架与封闭测试

9. **【需用户本人操作】在 Google Play Console 创建应用并开启 Play App Signing**：
   - 首次上传 AAB 时启用 Google Play App Signing（你的本地 keystore 作为 Upload Key，Google 保管实际分发签名密钥）。
   - 若使用了 FCM，将 Play Console → Setup → App signing 中的 **App signing key certificate SHA-256** 补填到 Firebase 项目设置里。
10. **【需用户本人操作】填写商店信息与合规表单**：
    - 填写中英文商店文案（见 [store-listing.md](store-listing.md)）、隐私政策网址 `https://fuyu.ing/privacy`。
    - 填写 Data Safety 数据安全表与前台服务权限说明（见 [privacy-and-compliance.md](privacy-and-compliance.md) 第三节）。
    - 个人账号须先在 **Closed testing（封闭测试）** 轨道邀请至少 12 名测试者连续测试满 14 天后，再申请开放 Production（正式版）发布（详见 [mobile-app-accounts-and-costs.md](../../research/platform/mobile-app-accounts-and-costs.md)）。

---

## 三、现有 `scripts/mobile/` 脚本盘点与缺口清单

> 按本阶段要求，此处仅盘点现有脚本并列出缺口，**本次不新增或修改脚本**；以下缺口留待 E113.19.12 后续出包阶段统一补齐。

### 1. 现有脚本盘点

| 现有文件 | 当前用途 | 对正式上架的局限 |
|---|---|---|
| `scripts/mobile/ios-release.mjs` | 在 Mac 上预构建并用 `Apple Development` 签名编译本地真机 / 模拟器 `Fuyu.app` 并直接安装运行 | 只走 `xcodebuild build`（输出 `.app`），**不支持** `archive`（`.xcarchive`）、`exportArchive`（App Store `.ipa`）、`Apple Distribution` 签名、同步递增 `buildNumber` 及上传 TestFlight |
| `scripts/mobile/android-build.ps1` | 在 Windows（winrel）独立浅克隆 `origin/main` 到 `E:\fm` 并执行 Gradle 构建，默认 `assembleDebug` | 仅 Windows PowerShell；硬编码 `-PreactNativeArchitectures=x86_64`（仅模拟器）；**无** Release keystore 签名注入、**无** `bundleRelease`（AAB）产物输出与检查、**无** `FUYU_GOOGLE_SERVICES_FILE` 透传、**无** `apksigner verify` 校验 |
| `scripts/mobile/android-emulator.ps1` | Windows 安卓模拟器启停与状态管理 | 仅开发测试用 |
| `scripts/mobile/fake-desktop.mjs` & `fake-desktop/` | 本机假电脑测试桩 | 仅开发测试与走查用 |
| `scripts/mobile/gen-licenses.mjs` | 生成手机端开源许可表 `licenses.generated.ts` | 构建前需手动记得运行，尚未纳入出包前自动核对 |
| `scripts/mobile/push-swift-check.mjs` | Mac 本机核对 iOS 通知扩展 Swift 解密向量 | 仅加密自检用 |

### 2. 上架出包缺失的脚本与配置能力（待后续阶段补齐）

| 优先级 | 缺失项 | 建议形态 | 必须完成的能力 |
|---|---|---|---|
| **P0** | **iOS TestFlight 归档与导出脚本** | 新增 `scripts/mobile/ios-testflight.mjs`（或为 `ios-release.mjs` 增加 `--archive` / `--export` 模式） | 1. 接收 `--build-number <整数>` 与 `--team <TeamID>`，同步写入主 App 与 `FuyuNotify` 扩展的 `MARKETING_VERSION` / `CURRENT_PROJECT_VERSION`。<br>2. 执行 `expo prebuild --clean` → `xcodebuild archive` → 校验 `main.jsbundle`、`PlugIns/FuyuNotify.appex`、`PrivacyInfo.xcprivacy` 与双端版本一致 → 生成临时 `ExportOptions.plist` 执行 `xcodebuild -exportArchive` 输出 `.ipa`。<br>3. 可选 `--upload` 参数通过环境变量中的 App Store Connect API Key 调用 `xcrun altool --upload-package`（无凭证时仅出 `.ipa` 并提示用 Transporter / Xcode Organizer 上传）。 |
| **P0** | **Android 正式签名配置插件与出包脚本** | 1. 在 `src/mobile/` 新增 Expo config plugin 注入 `signingConfigs.release`（只读环境变量 / 本机 gitignored properties，绝不硬编码口令），并支持 `FUYU_ANDROID_VERSION_CODE` 注入 `android.versionCode`。<br>2. 新增跨平台 `scripts/mobile/android-release.mjs`（或在 `android-build.ps1` 外提供 release 模式）。 | 1. 支持 `--format aab \| apk \| both`（分别跑 `bundleRelease` / `assembleRelease`）。<br>2. 正式包默认使用真机 ABI `armeabi-v7a,arm64-v8a`（不再硬编码 `x86_64`）。<br>3. 从环境变量读取 keystore 路径、alias、密码与可选 `FUYU_GOOGLE_SERVICES_FILE`；缺签名环境变量时明确报错而非静默回退到 debug 签名。<br>4. 产物输出后自动调用 `apksigner verify` / `jarsigner -verify` 校验正式签名并打印 SHA-256 指纹、包体积与路径。 |
| **P1** | **版本号与构建号统一读写入口** | `src/mobile/app.config.ts` 支持环境变量 `FUYU_IOS_BUILD_NUMBER`、`FUYU_ANDROID_VERSION_CODE`（以及决定后的 `ITSAppUsesNonExemptEncryption`、`supportsTablet`） | 避免每次出包手工改原生工程，确保 `expo prebuild --clean` 后配置零漂移、可重复出包。 |
| **P1** | **上架前一键自检脚本** | 新增 `scripts/mobile/release-preflight.mjs` | 在出包前自动核查：`https://fuyu.ing/privacy` 返回 200、`licenses.generated.ts` 无过期差异、`src/mobile` typecheck 与单测通过、`NSPrivacyTracking === false`、无 `debug` 签名或未授权占位文案、提醒核对 `NSFaceIDUsageDescription` 与 `supportsTablet`。 |
| **P2** | **EAS 配置（可选，按需）** | `src/mobile/eas.json` | 仅当维护者决定使用 Expo 云构建（免费档 15 次/月）替代本机 Xcode / Gradle 出包时再补；当前走纯本机出包无需引入 EAS 依赖。 |
