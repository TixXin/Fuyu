# 维护者本人操作手册：从账号到上架（E113.19.12）

> 本手册按先后顺序列出**只能由维护者本人操作**的全部步骤（涉及实名账号、付款、密钥生成、网页表单与点击发布）。
> - 本机命令行出包细节与产物检查见 [build-and-release-checklist.md](build-and-release-checklist.md)，本手册不重复命令内部细节。
> - 官方中继服务器搭建、域名与运维见 [hosted-relay-checklist.md](hosted-relay-checklist.md)，本手册只衔接推送密钥的放置位置。
> - 商店文案与审核备注直接复制自 [store-listing.md](store-listing.md)；隐私与合规逐条依据见 [privacy-and-compliance.md](privacy-and-compliance.md)。

---

## 现在到哪一步了（2026-12-13 核对）

**现在要你做的，按顺序：**

1. 进苹果后台看有没有待同意的协议，再建推送密钥（第 2 步，约 5 分钟）。
2. 打开 iPhone 上的浮屿，看原来配对的电脑还在不在，告诉做手机 App 的会话。你同意后它来装新版，装的时候手机要解锁。

| 步骤 | 状态 | 要你做什么 |
|---|---|---|
| 1. 苹果开发者账号与 App ID | **已完成** | 不用做 |
| 2. 苹果推送密钥 `.p8` | **下一步**：约定目录、证书文件夹、「下载」和桌面里都没找到，只有 Mac 公证用的那把 | 照第 2 步做 |
| 3. Firebase 安卓推送 | 可选，没做 | 先跳过 |
| 4. 隐私政策页 | **已完成**：中英文都已上线；`fuyu.ing` 经常打不开的问题 12-13 晚修好，修后连开 85 次全通 | 不用做，送审前再打开确认一次 |
| 真 iPhone 验收 | 没做；锁屏推送那部分要等第 2 步 | 见上面第 2 条 |
| 5–7. App Store Connect、隐私问卷、TestFlight | 没有开始的记录 | 等真机验收过了再做 |
| 8. 安卓正式签名库 | 没有建过的记录 | 要发安卓正式包时再做 |
| 9. Google Play | 可选，没做 | 先跳过 |

**Mac 版公证（任务 G1.13）已通过**，第一个公证过的 Mac 包在 v0.3.18-beta.1。它和手机 App 无关：手机 App 走 App Store 审核，不用公证。

**没核对到的**：苹果后台要你本人登录，没有进去看。有没有待同意的协议、有没有建过推送密钥、App 记录和发布证书，都以后台为准。

---

## ⚠️ 绝不能发进聊天或提交进仓库的敏感内容

下面这些文件和数值**只保存在你的密码管理器、离线加密备份或服务器受限密钥目录中**，绝对不要发进任何 AI 对话、微信/QQ 群、GitHub Issue，也不要 `git add` 进仓库：

1. **苹果 APNs 推送密钥**（`AuthKey_XXXXXXXXXX.p8`）与任何 App Store Connect API `.p8` 密钥
2. **Firebase 服务账号私钥 JSON**（`fcm.json`）与 **`google-services.json`**
3. **Android 正式签名库文件**（`fuyu-mobile-upload.keystore` / `.jks`）及其 **Keystore 口令、Key 口令**
4. **推送凭据加密口令**（`grant_secret`、`grant_secret_previous`）
5. **官方中继真实服务器地址、端口、SSH 登录信息与私有访问码**

---

## 第 1 步：苹果开发者账号与 App ID（已完成，不用再做）

账号在 2026-12-11 已经付费生效，这一步没有要你动手的：

- **个人开发者账号**：已生效，Mac 版签名和公证用的也是它。
- **证书**：Developer ID Application（Mac 版用）和 Apple Development（装到自己手机用）都在这台 Mac 上。上架用的 Apple Distribution 有没有还不知道，出商店包时由 Xcode 处理。
- **Xcode 登录**：已登录，真机包能自动签名，签出来的有效期是一年（免费账号只有 7 天）。
- **主 App ID `com.tixxin.fuyu.mobile`**：已登记，推送能力已开（签名描述文件里有推送权限）。
- **通知扩展 `com.tixxin.fuyu.mobile.notify`**：现在用团队的通配描述文件签名，装到自己手机上没问题。出商店包时脚本会让 Xcode 自动登记它；这一段还没实际跑过，跑的时候报错再处理。

钥匙串共享不用在后台勾选，描述文件默认就带本团队的钥匙串权限。Team ID 在 [Membership details](https://developer.apple.com/account/#/membership) 能看到，出包脚本会自己从 Xcode 读。

---

## 第 2 步：创建苹果推送密钥 `.p8`（开启 iOS 锁屏提醒必需）

> **和公证用的那把不是同一把。** 12-11 给 Mac 版公证建过一把 `.p8`，那是 App Store Connect API 密钥，不能发推送。这里要在开发者后台的 **Keys** 页另建一把勾了 APNs 的。

1. **去哪里**：
   - 先打开 [开发者账号首页](https://developer.apple.com/account)，看顶部有没有要你同意新协议的提示。有的话看过再同意，没同意可能挡住后面的出包和上架。
   - 再打开 [Certificates, Identifiers & Profiles → Keys](https://developer.apple.com/account/resources/authkeys/list)。列表里已经有勾了 APNs 的密钥、而且 `.p8` 文件还在手上，就不用再建，直接看第 4 点。
2. **点哪里 / 填什么**：
   - 点击左上角 **「+」**。
   - Key Name 填 `Fuyu Mobile APNs`。
   - 勾选 **Apple Push Notifications service (APNs)** → 点击 **Continue → Register**。
3. **得到什么**：
   - 页面上显示的 **Key ID**（10 位字符）——立刻记入密码管理器。
   - 点击 **Download** 下载 `AuthKey_<KeyID>.p8`（**苹果只允许下载一次，关闭页面后无法再次下载**）。
4. **放到哪里**：
   - 一份加密存入你的密码管理器长期备份。
   - **先在自己的 Mac 上测真推送（不用等服务器）**：把文件放到 `~/fuyu-keys/apns.p8`（仓库外面）。下载在「下载」文件夹里时，把 `<KeyID>` 换成你的再执行：
     ```bash
     mkdir -p ~/fuyu-keys && mv ~/Downloads/AuthKey_<KeyID>.p8 ~/fuyu-keys/apns.p8 && chmod 600 ~/fuyu-keys/apns.p8
     ```
     放好后告诉做手机 App 的会话「放好了」和 Key ID（Key ID 可以发，文件内容不能发）。推送网关可以先跑在这台 Mac 上，同一台 Mac 的浮屿经它发到你的 iPhone。
   - 一份按 [hosted-relay-checklist.md](hosted-relay-checklist.md) 第四节传到官方中继服务器的 `<密钥目录>/apns.p8`（权限 `600`），并把 Key ID、Team ID、`com.tixxin.fuyu.mobile` 填入服务器 `.env`。

---

## 第 3 步：准备 Firebase 安卓推送配置（可选，做 Android FCM 推送时做）

> 若首版先只发 iOS 或安卓暂不接 FCM，可先跳过本步。

1. **去哪里**：打开 [Firebase Console](https://console.firebase.google.com/)，创建一个新项目（例如 `fuyu-mobile`，创建时**关闭 Google Analytics**，保持零统计）。
2. **获取 `google-services.json`（给 Android 打包机用）**：
   - 在项目首页点击 **Add app → Android 图标**。
   - Android package name 填 **`com.tixxin.fuyu.mobile`**，App nickname 填 `Fuyu`。
   - Debug/Release SHA-1 可先留空（第 8 步建好正式签名库后再回来补填正式证书的 SHA-1 与 SHA-256）。
   - 点击 **Register app**，下载 **`google-services.json`**。
   - **放到哪里**：存到你本机/打包机仓库外的安全路径，出 Android 正式包时通过环境变量 `FUYU_GOOGLE_SERVICES_FILE` 指向它（勿提交进仓库）。
3. **获取 FCM 服务账号私钥 JSON（给推送网关服务器用）**：
   - 点击左上角齿轮 **Project settings → Service accounts → Firebase Admin SDK**。
   - 点击 **Generate new private key → Generate key**，下载一个 JSON 文件。
   - **放到哪里**：存入密码管理器备份，并按 [hosted-relay-checklist.md](hosted-relay-checklist.md) 第四节重命名为 `fcm.json` 放到服务器 `<密钥目录>/fcm.json`（权限 `600`）。

---

## 第 4 步：部署隐私政策页并确认中继节点状态

1. **部署官网隐私政策页**：
   - 已在 2026-12-13 晚上线：英文 `/privacy/`，中文 `/zh/privacy/`，`/privacy` 会按浏览器语言转过去。
   - **不要把本仓库的 `src/website/dist/` 部署到线上**：那是改版试验，不是线上官网，传上去会把整个官网（下载、更新、插件市场、社区）换掉。线上官网在旁边的 `fuyu-desktop` 仓库，改隐私政策就改那里的 `classic/src/data/privacyZh.ts`、`privacyEn.ts`，提交后运行 `GITHUB_TOKEN=$(gh auth token) pnpm site:deploy`；出问题用 `pnpm site:deploy --rollback` 退回。
   - **送审前必须稳定打得开**（苹果审核必查，打不开会拒审）：`fuyu.ing` 由 Cloudflare 上的 Worker `fuyu-proxy` 转到 `fuyu.tix.xin`，从 12-12 起这一段经常连不上（522）。12-13 晚换了新代码：读网页会自动重试，不行就用上次的副本，再不行跳到 `fuyu.tix.xin`。代码和退回办法在 `fuyu-desktop` 仓库的 `.claude/skills/deploy/SKILL.md`「fuyu.ing」。又变差时，隐私链接可以改用 `https://fuyu.tix.xin/privacy`，是同一个网站。
2. **若启用官方托管中继 / 推送网关**：按 [hosted-relay-checklist.md](hosted-relay-checklist.md) 完成服务器部署与健康检查；若首版暂不对外开放官方中继，保留 `OFFICIAL_RELAY_URL` 为空即可。

---

## 第 5 步：在 App Store Connect 创建 App 并填入商店材料

1. **去哪里**：打开 [App Store Connect → Apps](https://appstoreconnect.apple.com/apps)。
2. **新建 App**：点击 **「+」→ New App**，填写：
   - Platforms：勾选 **iOS**
   - Name：`浮屿 - 电脑 AI 远控`（主语言若选 English (U.S.) 则填 `Fuyu - Remote AI & Desk`）
   - Primary Language：简体中文（或 English (U.S.)，另一语言随后在右上角语言下拉框添加）
   - Bundle ID：选择 **`com.tixxin.fuyu.mobile`**
   - SKU：`fuyu-mobile`
   - User Access：Full Access → 点击 **Create**
3. **填入商店信息**：
   - 左侧 **App Information**：主分类选 **Productivity（效率）**，副分类选 **Developer Tools（开发者工具）**；确认 **License Agreement** 保持默认 **Apple's Standard EULA**（无需自定义协议）。
   - 左侧 **Pricing and Availability**：价格选 **Free（免费）**；**Availability（上架地区）**按已定路线，在工信部 App 备案拿到前**取消勾选 China mainland（中国大陆）**，保留其余目标地区。
   - 左侧 **iOS App 0.1.0**：分别切到 **简体中文** 与 **English (U.S.)**，从 [store-listing.md](store-listing.md) 逐项复制名称、副标题、宣传文本、关键词、完整描述、支持网址（`https://github.com/TixXin/fuyu/issues`）与营销网址（`https://fuyu.ing`）。
   - 上传 iPhone 商店截图（iPhone 6.9" / 6.7" / 6.5"；首版已在 `src/mobile/app.config.ts` 设置 `ios.supportsTablet: false`，iPad 上以 iPhone 兼容方式运行，**无需上传 iPad 截图**）。
   - 在 **App Review Information** 中**取消勾选 Sign-in required**，将 [store-listing.md](store-listing.md) 第五节的英文审核备注粘贴进 **Notes**。

---

## 第 6 步：填写 App Store 隐私问卷（App Privacy）

1. **去哪里**：App Store Connect 左侧 **App Privacy**。
2. **Privacy Policy URL**：填 **`https://fuyu.ing/privacy`** → 保存。
3. **点 Get Started，按下面勾选**（已与 `src/mobile/app.config.ts` 中的 `NSPrivacyCollectedDataTypes` 对齐，逐条代码依据见 [privacy-and-compliance.md](privacy-and-compliance.md)）：
   - **Do you or your third-party partners collect data from this app?** → 选 **Yes**（若首版完全未开放官方中继和官方推送网关，且已同步调整 `NSPrivacyCollectedDataTypes`，才选 No）。
   - 数据类型列表里**只勾选这一项**：**Identifiers → Device ID**；其余所有类别全部留空不勾。
   - 点击 **Device ID** 卡片进入细项：
     - 用途（Purposes）：只勾选 **App Functionality**
     - Linked to the user's identity? → 选 **No**
     - Used for tracking purposes? → 选 **No**
   - 确认预览页显示「Data Not Linked to You — Identifiers (Device ID)」，点击 **Publish**。

---

## 第 7 步：出 TestFlight 包、填写出口合规并添加测试员

1. **在 Mac 上本地出包（含全套自动校验）**：
   - 先用 `--dry-run` 预演，再运行正式归档命令（详见 [build-and-release-checklist.md](build-and-release-checklist.md)）：
     ```zsh
     node scripts/mobile/ios-release.mjs --app-store --dry-run
     node scripts/mobile/ios-release.mjs --app-store
     ```
   - 得到经校验的 `.ipa`（默认不自动上传，也不接触任何口令）。
2. **上传到 App Store Connect**：
   - 方式 A：打开 Xcode → **Window → Organizer → Archives**，选中最新归档点 **Distribute App → App Store Connect → Upload**。
   - 方式 B：从 Mac App Store 安装免费官方工具 **Transporter**，用你的 Apple ID 登录后把 `.ipa` 拖进去点 **Deliver**（或在执行脚本时加 `--upload` 自动用 Transporter 打开）。
3. **等待处理并回答出口合规（Export Compliance）**：
   - 上传后约 5–20 分钟，在 App Store Connect → **TestFlight → iOS Builds** 中该构建旁会出现 **Missing Compliance → Manage**。
   - 第 1 问 *Does your app use encryption?* → 选 **Yes**（源码使用了 TLS 及应用层 ECDH P-256 / AES-256-GCM）。
   - 第 2 问 *Does your app qualify for any of the exemptions?* → **以下两个选项必须由你本人决定**（详细事实与依据见 [privacy-and-compliance.md](privacy-and-compliance.md) 第四节）：
     - **选项 A（Yes，符合豁免）**：按公开开源 + 标准公开算法豁免申报（需自行核实向 BIS / NSA 发送一次性开源通知邮件及法国区规则）。
     - **选项 B（No，非豁免常规申报）**：按大众市场加密软件走 BIS 自归类/年度报告与法国加密声明（或暂不在法国区上架）。
   - 确定你的长期选择后，如希望以后不再每次弹窗，可把对应的 `ITSAppUsesNonExemptEncryption` 写入 `src/mobile/app.config.ts`。
4. **添加 TestFlight 测试员**：
   - **内部测试（给自己真机用，免审立即安装）**：TestFlight 左侧 **Internal Testing → 点「+」新建组**（如 `Me`）→ 勾选自己的 Apple ID → 在手机上装好 TestFlight App 即可安装并实测 APNs 生产环境锁屏推送。
   - **外部测试（给群友/测试者用）**：左侧 **External Testing → 点「+」新建组** → 添加测试员邮箱或生成公开邀请链接 → 填写 **What to Test**（可用演示模式说明）→ 提交一次 TestFlight Beta App Review（通常 1 天内通过）。
5. **确认无误后正式送审**：回到 **App Store → iOS App 0.1.0 → Build** 选中已通过实测的构建 → 点击右上角 **Add for Review → Submit to App Review**。

---

## 第 8 步：生成并备份 Android 正式签名库（出正式 APK / AAB 必需）

> ⚠️ **同一包名（`com.tixxin.fuyu.mobile`）终生绑定这把签名密钥；一旦丢失，老用户无法覆盖升级。务必在生成当天做两份异地离线加密备份。**

1. **在你的电脑上生成签名库**（放在仓库**外面**的目录，例如 `~/fuyu-keys/`）：
   ```bash
   mkdir -p ~/fuyu-keys
   keytool -genkeypair -v -storetype PKCS12 \
     -keystore ~/fuyu-keys/fuyu-mobile-upload.keystore \
     -alias fuyu-mobile \
     -keyalg RSA -keysize 2048 -validity 10000
   ```
   - 按提示设置一个强 **Keystore 口令**、填证书信息（姓名/组织可写个人名或 `Fuyu`），Key 口令可与 Keystore 口令一致或单独设置。
2. **立刻备份与记录指纹**：
   - 把 `fuyu-mobile-upload.keystore` 文件与两串口令同时存入密码管理器 + 一份离线加密 U 盘/备份盘。
   - 导出并记下证书 SHA-1 / SHA-256 指纹（填 Firebase 与国内 App 备案会用到）：
     ```bash
     keytool -list -v -keystore ~/fuyu-keys/fuyu-mobile-upload.keystore -alias fuyu-mobile
     ```
3. **出签名好的 APK 与 AAB**（详情见 [build-and-release-checklist.md](build-and-release-checklist.md)）：
   - 先演练：`node scripts/mobile/android-release.mjs --dry-run`
   - 设置环境变量 `FUYU_ANDROID_KEYSTORE_PATH`、`FUYU_ANDROID_KEY_ALIAS`、`FUYU_ANDROID_KEYSTORE_PASSWORD`、`FUYU_ANDROID_KEY_PASSWORD`（以及可选 `FUYU_GOOGLE_SERVICES_FILE`），**在 winrel 的终端里**运行 `node scripts/mobile/android-release.mjs --local`（签名库文件也放在 winrel 上；从 Mac 跑不行，口令和签名库不会带过去），编出已签名且校验通过的 `app-release.apk` 和 `app-release.aab`。
   - **GitHub Releases 直接分发**：把 `app-release.apk` 重命名为 `fuyu-mobile-v0.1.0-release.apk`，算好 SHA-256 一并上传到 `mobile-v0.1.0` Release。

---

## 第 9 步：Google Play Console 上架（可选，面向海外安卓用户）

1. **注册账号**：打开 [Google Play Console](https://play.google.com/console/signup)，支付一次性注册费 **US$25**，按引导完成个人身份证件与安卓设备验证（注意：个人账号开始收款后会公开地址；当前版本免费不收款，详见 [mobile-app-accounts-and-costs.md](../../research/platform/mobile-app-accounts-and-costs.md)）。
2. **创建应用**：点 **Create app**，应用名填 `Fuyu - Remote AI & Desk`（中文另加 `zh-CN` 本地化），选 **App → Free**。
3. **启用 Play App Signing 并回填 Firebase（如用 FCM）**：
   - 进入 **Test and release → Production / Closed testing** 首次上传 `app-release.aab` 时，接受 **Google Play App Signing**（你的本地 keystore 作为 Upload Key）。
   - 上传后进入 **Setup → App signing**，复制 **App signing key certificate SHA-256**，回到第 3 步的 Firebase Console 补填进去并重新下载 `google-services.json`。
4. **填写商店与合规表单**：
   - **Store listing**：从 [store-listing.md](store-listing.md) 复制中英文名称、简短说明、完整描述与截图。
   - **App content → Privacy policy**：填 `https://fuyu.ing/privacy`。
   - **App content → Data safety**：按 [privacy-and-compliance.md](privacy-and-compliance.md) 第三节勾选。
   - **App content → Foreground service permissions**：对 `FOREGROUND_SERVICE_CONNECTED_DEVICE` 勾选对应说明，写明「保持连接开关（2026-12-17 起新装（含从没存过提醒设置的老用户）默认开，设置里可随时关，配对电脑且 App 在前台后启动并常驻一条通知），用于无谷歌服务设备或需要实时提醒时维持与自己电脑的加密连接」，按提示附一段简短录屏。
5. **完成个人账号 14 天封闭测试**：
   - 在 **Closed testing** 轨道上传 AAB，邀请至少 **12 名测试者**连续保持加入满 **14 天**后，点击申请开放 **Production（正式版）**发布。
