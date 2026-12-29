# 手机 App 装到真机

手机远控 App（`src/mobile`）最新正式版（0.2.0）已上架 [App Store](https://apps.apple.com/app/id6848802657)，并在 GitHub Releases 发布正式签名 [Android 安装包](https://github.com/TixXin/fuyu/releases/tag/mobile-v0.2.0)。本页说明如何自行编译并签名装到真机，供开发、内测和本地真机验证使用。电脑端需安装「手机远控」插件 0.39.0 以上（0.2.0 局域网 6 位核对码配对要求该版本以上；旧版插件仍可扫码配对）。

## iPhone

签名要用你自己的 Apple ID，这一步只能本人做。

### 准备（只做一次）

1. **Mac**：装 Xcode 27，打开一次让它装完组件。在 Xcode → Settings → Accounts 里加上你的 Apple ID。App 带推送能力，签名要付费的开发者账号（免费的个人 Team 签不出来），签出来的包能用一年。
2. **iPhone**：用数据线连 Mac，手机上点「信任此电脑」。然后打开 设置 → 隐私与安全性 → 开发者模式，打开后重启手机。重启后再确认一次「打开」。
3. **仓库**：
   ```bash
   cd src/mobile
   pnpm install
   ```
   Xcode 27.0 编不过 `expo-dev-launcher` 的问题已经用仓库里的补丁（`src/mobile/patches/`）修好，不用手改 `node_modules`。

### 一条命令装独立版

手机插着或和 Mac 在同一个 Wi‑Fi、已解锁，在仓库根目录运行：

```bash
node scripts/mobile/ios-release.mjs
```

它生成原生工程、用 Xcode 里登录的团队自动签名、编 Release 包、装到手机并打开。代码打在包里，不需要 Metro。脚本不新建、不吊销证书；钥匙串里没有 Apple Development 证书时直接停下。第一次用这个 Team 签通知扩展时，Xcode 会在开发者账号里登记 `com.tixxin.fuyu.mobile` 和 `com.tixxin.fuyu.mobile.notify` 两个 App ID。连着几台手机时加 `--device <UDID>`，有多个团队时加 `--team <Team ID>`；只编模拟器包用 `--simulator`，装进某台模拟器加 `--install "<名字>"`。

### 设签名

用 Xcode 手动签时：

1. 第一次需要生成原生工程：`npx expo prebuild --platform ios`。`src/mobile/ios/` 已经有了就跳过。
2. 用 Xcode 打开 `src/mobile/ios/Fuyu.xcworkspace`，左边选 Fuyu 工程 → TARGETS 里的 Fuyu → Signing & Capabilities：
   - 勾上 Automatically manage signing，Team 选付费的开发者团队；TARGETS 里的 FuyuNotify（通知扩展）也照样选。
   - Bundle Identifier 不要改：通知扩展的 ID 和两边共享的钥匙串组都跟着它。

### 装到手机

二选一：

- **开发版**：改了代码会实时更新，手机要和 Mac 连同一个 Wi‑Fi。
  ```bash
  npx expo run:ios --device
  ```
  会列出连着的设备，选你的 iPhone。Mac 上的 Metro 要一直开着，App 从它那里加载代码。
- **独立版**：代码打进包里，不需要 Metro，可以带出门测中继。
  ```bash
  npx expo run:ios --device --configuration Release
  ```

第一次打开时：
- 如果提示「不受信任的开发者」，到 设置 → 通用 → VPN与设备管理，点开你的 Apple ID，选「信任」。
- 打开后会请求两个权限：「本地网络」要允许，不然找不到电脑；「相机」用来扫配对码。
- 换成带通知扩展的版本后，原来的配对不用重做：身份密钥和已配对列表只放主 App 自己的钥匙串组，扩展只拿得到每台电脑的推送密钥。更新后先打开一次 App，锁屏提醒才会显示内容，在那之前只有通用文案。

## 安卓

安卓用打好的 APK（release 配置，带 arm64-v8a 和 x86_64 两种架构；签名用的是 Expo 模板自带的调试证书，只能用来测试）。

- **手机连着电脑**：打开开发者选项里的 USB 调试，然后运行 `adb install -r <apk 路径>`。
- **把 APK 发到手机上**：在手机上点开安装，按提示允许「安装未知应用」。

自己出包的方法：在 `src/mobile` 里先运行 `npx expo prebuild --platform android`，再运行 `cd android && ./gradlew assembleRelease -PreactNativeArchitectures=arm64-v8a,x86_64`，产物在 `android/app/build/outputs/apk/release/`。Windows 上把 `./gradlew` 换成 `.\gradlew.bat`。如果 CMake 报找不到，就在 `local.properties` 里写上 `cmake.dir=<SDK>/cmake/<版本>`。

「敏感页面禁止截屏」（设置 → 安全与外观，只有安卓有，默认开）：扫码和粘贴配对码、核对码、自建中转访问码、有审批内容的页面、剪贴板和电脑画面加了系统的防截屏标记（`FLAG_SECURE`），截屏、录屏和多任务界面都看不到内容，屏幕共享里也是黑的。会话列表和没有待批内容的会话页等其他页面不加，照常能截图反馈问题，多任务界面也会照常显示。演示模式不加。标记没加上时，粘贴配对码和往电脑里打字的输入框不打开，提示原因并收回这次点击，恢复后要自己再点一次；页面还开着时每秒重试，也可以关掉这个开关再打开。系统暂时没有可用窗口（刚切回来、正在重建）时也算没加上，窗口回到前台会重新加。

iOS 没有这个开关：App 离开前台时整个盖一层遮罩（`src/mobile/src/ui/PrivacyCover.tsx`）。安卓进后台前系统已经截好了预览图，遮罩挡不住，所以安卓不盖，只靠防截屏标记。

## 连上电脑

先在电脑上打开手机远控：浮屿 设置 → 手机远控，打开「开启手机远控」。没打开时，手机既找不到电脑，也扫不了码。想让同一 Wi‑Fi 下的手机不扫码自己找到电脑，再勾选「让同一 Wi‑Fi 下的手机找到这台电脑」：它从手机远控 0.38.1 起默认关，老用户更新后也会关，只在可信的网络里临时打开，配好就关。

用 `pnpm tauri dev` 起的开发版岛加载的是上一次编出来的插件，不会自动用仓库里最新的「手机远控」。先运行 `pnpm plugin:dev mobile-bridge`，再重开手机远控。设置里显示的版本号低于 0.3.0，就说明没有换过来。

- **同一个 Wi‑Fi**（电脑上要先打开「让同一 Wi‑Fi 下的手机找到这台电脑」）：首页会自己出现「找到 N 台电脑」，每台带公钥指纹，找到好几台时对照电脑设置页的「本机指纹」选自己那台。点「连接」后两边显示同一个 6 位核对码：手机上点「核对码一致」，电脑上点「码一致，允许」，两边都确认才算配好。手机 App 需要新版（旧版 App 走这条路会被拒绝，改用扫码）。
- **扫码**：在电脑上打开 设置 → 手机远控 → 生成配对二维码，用手机扫。
- **出门用中继**：电脑上「手机远控」打开中继，填中继地址和接入码（测试中继的地址和接入码找管理员要）。手机下次连上电脑时，电脑会把中继信息加密发过来，不用重新配对；之后离开家里的网络也能连。
- **自托管**：手机 设置 → 连接方式 → 自托管服务器，填你自己部署的中继地址和接入码。

## 网页版

网页版是同一套代码导出的静态页（在 `src/mobile` 里运行 `pnpm export:web`，产物在 `dist/web`），还没上线。部署时：

- **必须放在独立的源上**，例如 `https://remote.fuyu.tix.xin/`，不能放在官网 `fuyu.tix.xin` 下面的路径里，也不能和文档分享页、别的网页同源。同源的页面共用 `localStorage` 和 IndexedDB，任何一页被注入脚本都能拿到配对数据。App 里写死了官网的几个域名（`src/mobile/src/core/webOrigin.ts`），网页版在这些域名下打开时不让配对，提示改用独立网址或手机 App。
- 默认部署在根路径；确实要放子路径时，导出前设环境变量 `FUYU_WEB_BASE_URL`（例如 `/app`），那个源上也不能有别的页面。
- 只能用 HTTPS（`localhost` 调试除外）：不是 HTTPS 时浏览器不给 WebCrypto，网页版用不了。HTTPS 页面连不了 `ws://`，所以网页版只走中继的 `wss://`。
- 给这个源加严格的 CSP：`script-src 'self'`，`connect-src` 只放中继的 `wss:` 地址，`frame-ancestors 'none'`。
- 自托管的 Docker 部署同样要给网页版单独一个域名或端口，不和自己的其他网站同源。

网页版的身份私钥是浏览器生成的不可导出密钥（`extractable: false`），存在 IndexedDB 的 `fuyu-keys` 库里，页面脚本能用它但读不出原始密钥；老版本存在 `localStorage` 的密钥第一次打开时迁过去并删掉，已配对的电脑不用重配（2026-12-21 起，E113.19.71）。读库出错时提示刷新重试，不会生成新密钥盖掉原来的；浏览器存不住密钥时（常见于隐私窗口）直接提示换普通窗口或手机 App，不配对。浏览器拒绝打开 IndexedDB 也算存不住。配了几台电脑时，会话页和电脑页同样显示这两种提示。

## 真机要测的

模拟器测不到下面这几样：
- 安卓模拟器在 NAT 后面，收不到电脑的局域网广播。
- iOS 模拟器没有真实的 Wi‑Fi 切换。
- 两种模拟器都没有真实的相机。

| 看什么 | 怎么算通过 |
|---|---|
| 局域网发现 | iPhone 和安卓手机都能在首页看到电脑，名字和地址对得上 |
| 点连接 | 两边显示同一个核对码；手机点「核对码一致」、电脑点「码一致，允许」后显示「已连接 · 局域网」；电脑点拒绝显示「电脑上拒绝了这次连接」，手机点「不一致，取消」显示核对码不一致、请改用扫码 |
| 扫码配对 | 相机能扫出电脑上的二维码，扫完就连上 |
| 走中继 | 手机关掉 Wi‑Fi 改用流量，过一会儿显示「已连接 · 中继」，会话列表正常刷新 |
| 回到 Wi‑Fi | 连着中继时打开家里的 Wi‑Fi，一两秒内自己换成「局域网」；换到一个连不到电脑的 Wi‑Fi 时，继续走中继，不掉线 |

## 后续待办

- 远程推送还要账号本人在苹果开发者网站建推送密钥（`.p8`），放到推送服务器的环境变量里；安卓要有 Firebase 项目的 `google-services.json`，编包时用环境变量 `FUYU_GOOGLE_SERVICES_FILE` 指给它。两样都没有时 App 照样能编能用，只是收不到远程推送。
- 正式发布状态与后续上架事项见 [launch-status.md](../releases/mobile/launch-status.md)。
