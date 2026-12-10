---
name: fuyu-mobile-sim
description: ALWAYS invoke BEFORE running, installing, screenshotting or clicking through the Fuyu phone app (src/mobile) on the iOS simulator or the Android emulator, including starting or stopping the emulator, a deep link, or the first Android build. Do NOT run expo run:ios, expo run:android, adb or xcrun simctl for the phone app without loading this skill first. Do NOT invoke for the desktop island on real machines, the website, or the promo video renderer. 触发：模拟器里跑一下、装到模拟器、iOS 模拟器、安卓模拟器、安卓上看看、在安卓上试试、给手机 App 截个图、手机 App 点一遍、模拟器起不来、安卓模拟器卡住、我想看模拟器。
---

# 手机 App 在模拟器里跑

做完的标准：App 装进模拟器，截图或读界面确认过要看的地方；用完关掉自己开的安卓模拟器（`-Mode stop`）。winrel 上只有一台虚拟手机，开着会占 4 GB 内存，别的会话也要用它。

| | iOS | 安卓 |
|---|---|---|
| 机器 | Mac（iOS 模拟器） | winrel（Mac 磁盘不够装 Android SDK） |
| 怎么操作 | Claude 应用自带的 iOS 模拟器面板（`mcp__Claude_Code_iOS_Simulator__control`） | adb，在 winrel 上跑，或从 Mac 经 ssh 隧道 |
| 给用户看 | 面板 `attach` | 带窗口启动，用户用 RustDesk 看 winrel 桌面 |

## iOS

1. 用户要看，就先 `attach`，再编。在 `src/mobile` 里跑 `pnpm ios`（`expo run:ios`）编原生工程，产物是 `src/mobile/ios/build/Build/Products/Debug-iphonesimulator/Fuyu.app`。只改了 JS 不用重编，Metro 会热更新；新加原生模块（`react-native-svg` 这类）才要重编。
2. 面板用 `launch` 装这个 `.app`，再 `screenshot` / `inspect` / `tap`。深链用 `open_url`，App 的 scheme 是 `fuyu`（例：`fuyu:///?demo=found`）。
3. 坑：
   - 编译报没有 iOS 运行时：跑 `xcodebuild -downloadPlatform iOS`。
   - Xcode 27.0 编不过 `expo-dev-launcher`（它用了 27.1 SDK 才有的 API）。现状和绕法看 `docs/tasks/E/E113.6.md`「交接」，不要在 `node_modules` 里再改一份：重装依赖就丢，别的会话也不知道。

## 安卓（winrel）

装在用户目录：SDK 在 `%LOCALAPPDATA%\Android\Sdk`，JDK 在 `%LOCALAPPDATA%\Android\jdk`，用户环境变量 `ANDROID_HOME`、`JAVA_HOME`、`Path` 都已设好。虚拟手机只有一台 `medium_phone`（Android 16，带 Play 商店的镜像）。管 SDK 用谷歌的 `android` 命令（在 `cmdline-tools\latest\bin`，取代 `sdkmanager` / `avdmanager`），每次带 `--no-metrics` 关掉用量统计。

**远程执行**：PowerShell 脚本先在本机写好，`scp` 到 `C:\Users\tixxin\fuyu-aitest\android\`，再执行 `ssh winrel "powershell -NoProfile -ExecutionPolicy Bypass -File C:/Users/tixxin/fuyu-aitest/android/<脚本>.ps1"`。别在 ssh 命令行里直接写 `$env:`，会被本机 zsh 和远端 shell 先吃掉。

**开关模拟器**一律用仓库里的 `scripts/mobile/android-emulator.ps1`：先 `scp` 到 `C:/Users/tixxin/fuyu-aitest/android/android-emulator.ps1`（每次都拷，免得 winrel 上是旧版），再按上面的方式带 `-Mode <status|headless|window|stop>` 跑。它会等到开机完成或关干净才返回。
- 先跑 `status`。已经在跑而且不是你开的，问用户或那个会话，不要停。
- 只有自己要看：用 `headless`，不打扰 winrel 桌面。用户要看：用 `window`，它注册并启动计划任务 `FuyuAndroidEmulator`，在桌面会话里开窗口。两种方式共用同一台虚拟手机，换方式前先 `stop`。
- 每次都冷启动（`-no-snapshot`），开机要 25–130 秒，装的 App 和数据都保留。不要改回快照启动：带窗口运行后关掉，再加载快照会卡在 `offline`。
- 不要在 ssh 里直接跑 `emulator` 或 `android emulator start`：进程跟着 ssh 会话，ssh 断开时会被一起杀掉，或者把 ssh 卡住。这个脚本用 WMI 和计划任务把它拉到会话外面。

**adb 操作**（在 winrel 上用 `%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe`）：
- 从 Mac 操作：先开隧道 `ssh -f -N -o ExitOnForwardFailure=yes -L 15037:127.0.0.1:5037 winrel`，之后用 `adb -H 127.0.0.1 -P 15037 <命令>`。`pull` 和 `install` 的本地路径都在 Mac 上。用完关掉：`pkill -f "15037:127.0.0.1:5037"`。
- 截图：`adb shell screencap -p /sdcard/s.png`，再 `adb pull /sdcard/s.png <本地文件>`。别在 PowerShell 里用 `exec-out screencap -p > 文件`，重定向会把二进制写坏。
- 读界面：`adb shell uiautomator dump /sdcard/ui.xml`，再 `adb shell cat /sdcard/ui.xml`，按 `text` 找元素，从 `bounds="[x1,y1][x2,y2]"` 算出中心点，然后 `adb shell input tap <x> <y>`。坐标是 1080×2400 的物理像素。
- 输入文字 `adb shell input text <文字>`；按键 `adb shell input keyevent KEYCODE_BACK`（或 `KEYCODE_HOME`）；深链 `adb shell am start -a android.intent.action.VIEW -d "fuyu:///?demo=found"`；装包 `adb install -r <apk>`。
- 没有设备时 `adb shell` 会一直等下去：先确认 `adb devices` 里有 `emulator-5554 device`。
- 不登录 Google 账号（Play 商店镜像会提示登录）：那是用户的账号。

**安卓开发包**还没人编过。预计的走法：在 winrel 的主工作区 `E:\Projects\fuyu` 拉到含 `src/mobile` 的提交，模拟器开着，`cd src\mobile` 后装依赖，再 `pnpm android`（`expo run:android`：用 Gradle 编、装进正在跑的模拟器、在 winrel 上起 Metro）。第一个编通的会话把实际命令和踩到的坑写进这一节。
