---
name: fuyu-mobile-sim
description: ALWAYS invoke BEFORE running, installing, screenshotting or clicking through the Fuyu phone app (src/mobile) on the iOS simulator or the Android emulator, including starting or stopping the emulator, a deep link, or the first Android build. Do NOT run expo run:ios, expo run:android, adb or xcrun simctl for the phone app without loading this skill first. Do NOT invoke for the desktop island on real machines, the website, or the promo video renderer. 触发：模拟器里跑一下、装到模拟器、iOS 模拟器、安卓模拟器、安卓上看看、在安卓上试试、给手机 App 截个图、手机 App 点一遍、模拟器起不来、安卓模拟器卡住、我想看模拟器。
---

# 手机 App 在模拟器里跑

做完的标准：App 装进模拟器，截图或读界面确认过要看的地方。

**每种模拟器只开一台，会话轮流用（用户定）**：几个会话各开一台、各编一遍，Mac CPU 会跑满。
- iOS 固定用 `iPhone 17`：`attach` / `launch` 都传 `device: "iPhone 17"`。不传的话工具会给每个会话另分一台没人用的，一下开出好几台。安卓只有 winrel 上那台 `medium_phone`。
- 同一时间只一个会话在上面点和截图，别的会话先做别的或只读界面。用完不关，下一个会话直接接着用。
- iOS 开发包只编一次：大家在同一工作区、连同一个 Metro，改 JS 靠 Metro 刷新就能看到。只有改了原生依赖（`package.json` 里的原生模块、`app.json` 插件、`ios/` 下的东西）才重跑 `expo run:ios`，Xcode 编译最吃 Mac CPU。
- 安卓上能验的优先在安卓上验，省 Mac CPU。
- 实时画面面板只在用户要看时 `attach`，看完 `detach`；自己验证用 `screenshot` / `inspect`，不用面板。

| | iOS | 安卓 |
|---|---|---|
| 机器 | Mac（iOS 模拟器） | winrel（Mac 磁盘不够装 Android SDK） |
| 怎么操作 | Claude 应用自带的 iOS 模拟器面板（`mcp__Claude_Code_iOS_Simulator__control`） | adb，在 winrel 上跑，或从 Mac 经 ssh 隧道 |
| 给用户看 | 面板 `attach` | 带窗口启动，用户用 RustDesk 看 winrel 桌面 |

**连假电脑，不连用户的真电脑**：在仓库根后台跑 `node scripts/mobile/fake-desktop.mjs`，另开命令 `node scripts/mobile/fake-desktop.mjs ctl <命令>` 配对、换场景（空数据、200 个会话、报错、老版本电脑、没权限）、来审批、断线，命令表看 `--help`。局域网发现里只点名字是「假电脑」的那台：别的是用户正在用的电脑，点了会在上面弹配对请求。

**Metro 不带 `CI=1`**：带了不监听文件，App 一直跑启动那一刻的代码，改完看到的还是旧的。

## iOS

1. 用户要看，就先 `attach`，再编。在 `src/mobile` 里跑 `pnpm ios`（`expo run:ios`）编原生工程，产物是 `src/mobile/ios/build/Build/Products/Debug-iphonesimulator/Fuyu.app`，已有就直接装，什么时候重编见上面。
2. 面板用 `launch` 装这个 `.app`，再 `screenshot` / `inspect` / `tap`。深链用 `open_url`，App 的 scheme 是 `fuyu`（例：`fuyu:///?demo=found`）。
3. 坑：
   - 编译报没有 iOS 运行时：跑 `xcodebuild -downloadPlatform iOS`。
   - Xcode 27.0 编不过 `expo-dev-launcher`（它用了 27.1 SDK 才有的 API）。现状和绕法看 `docs/tasks/0-archive/E/E113.6.md`「交接」，不要在 `node_modules` 里再改一份：重装依赖就丢，别的会话也不知道。

## 安卓（winrel）

装在用户目录：SDK 在 `%LOCALAPPDATA%\Android\Sdk`，JDK 在 `%LOCALAPPDATA%\Android\jdk`，用户环境变量 `ANDROID_HOME`、`JAVA_HOME`、`Path` 已设好，但 ssh 会话读不到，自己写的脚本要先设这几个变量（照 `scripts/mobile/android-build.ps1` 开头）。虚拟手机只有一台 `medium_phone`（Android 16，带 Play 商店的镜像）。管 SDK 用谷歌的 `android` 命令（在 `cmdline-tools\latest\bin`，取代 `sdkmanager` / `avdmanager`），每次带 `--no-metrics` 关掉用量统计。

**远程执行**：PowerShell 脚本先在本机写好，`scp` 到 `C:\Users\tixxin\fuyu-aitest\android\`，再执行 `ssh winrel "powershell -NoProfile -ExecutionPolicy Bypass -File C:/Users/tixxin/fuyu-aitest/android/<脚本>.ps1"`。别在 ssh 命令行里直接写 `$env:`，会被本机 zsh 和远端 shell 先吃掉。

**开关模拟器**一律用仓库里的 `scripts/mobile/android-emulator.ps1`：先 `scp` 到 `C:/Users/tixxin/fuyu-aitest/android/android-emulator.ps1`（每次都拷，免得 winrel 上是旧版），再按上面的方式带 `-Mode <status|headless|window|stop>` 跑。它会等到开机完成或关干净才返回。
- 先跑 `status`。已经在跑就直接用，不要停也不要换方式；没在跑优先用 `window` 开，用户能在 winrel 桌面上看到。
- 启动前脚本会把模拟器的崩溃报告设成「从不发送」并删掉留下的崩溃转储：`stop` 是强制结束进程，下次启动会先弹「Android Emulator closed unexpectedly」的框，不点掉就一直不开机。
- 只有自己要看：用 `headless`，不打扰 winrel 桌面。用户要看：用 `window`，它注册并启动计划任务 `FuyuAndroidEmulator`，在桌面会话里开窗口。两种方式共用同一台虚拟手机，换方式前先 `stop`。
- 每次都冷启动（`-no-snapshot`），开机要 25–130 秒，装的 App 和数据都保留。不要改回快照启动：带窗口运行后关掉，再加载快照会卡在 `offline`。
- 不要在 ssh 里直接跑 `emulator` 或 `android emulator start`：进程跟着 ssh 会话，ssh 断开时会被一起杀掉，或者把 ssh 卡住。这个脚本用 WMI 和计划任务把它拉到会话外面。

**adb 操作**（在 winrel 上用 `%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe`）：
- 从 Mac 操作：先开隧道 `ssh -f -N -o ExitOnForwardFailure=yes -L 15037:127.0.0.1:5037 -R 18081:127.0.0.1:8081 -R 18787:127.0.0.1:8787 winrel`（`-R` 两段把 Mac 上的 Metro 和本地中转借给 winrel，配下面的 `adb reverse` 用），之后用 `adb -H 127.0.0.1 -P 15037 <命令>`。`pull` 和 `install` 的本地路径都在 Mac 上。用完关掉：`pkill -f "15037:127.0.0.1:5037"`。
- 截图：`adb shell screencap -p /sdcard/s.png`，再 `adb pull /sdcard/s.png <本地文件>`。别在 PowerShell 里用 `exec-out screencap -p > 文件`，重定向会把二进制写坏。
- 读界面：`adb shell uiautomator dump /sdcard/ui.xml`，再 `adb shell cat /sdcard/ui.xml`，按 `text` 找元素，从 `bounds="[x1,y1][x2,y2]"` 算出中心点，然后 `adb shell input tap <x> <y>`。坐标是 1080×2400 的物理像素。 报 `could not get idle state` 是 App 里的水母动画一直在动：先把 `animator_duration_scale`、`transition_animation_scale`、`window_animation_scale` 三项用 `adb shell settings put global <项> 0` 关掉，用完改回 1。
- 输入文字 `adb shell input text <文字>`；按键 `adb shell input keyevent KEYCODE_BACK`（或 `KEYCODE_HOME`）；深链 `adb shell am start -a android.intent.action.VIEW -d "fuyu:///?demo=found"`；装包 `adb install -r <apk>`。
- 没有设备时 `adb shell` 会一直等下去：先确认 `adb devices` 里有 `emulator-5554 device`。
- 不登录 Google 账号（Play 商店镜像会提示登录）：那是用户的账号。

**编安卓开发包**用仓库里的 `scripts/mobile/android-build.ps1`（同样先 `scp` 过去再跑，耗时几分钟，放后台）。它把 `origin/main` 稀疏克隆到 `E:\fm`，装依赖、`expo prebuild`、Gradle 只编模拟器要的 x86_64，产物是 `E:\fm\src\mobile\android\app\build\outputs\apk\debug\app-debug.apk`。
- 编的是已推到 `origin/main` 的代码。不在 winrel 的主工作区 `E:\Projects\fuyu` 里编：那是 Windows 会话的本地 `main`，路径也太长。只改了 JS 不用重编，Mac 上的 Metro 热更新；改了原生依赖或换了 CMake 加 `-Clean`。
- 脚本里处理了两个坑，改脚本时别改回去：pnpm 默认的链接式 `node_modules` 让 CMake 每次都以为目录变了（`build.ninja still dirty after 100 tries`），所以用 `--config.node-linker=hoisted` 平铺装；SDK 默认 CMake 3.22 带的 ninja 不认超过 260 字符的路径（`Filename longer than 260 characters`），所以在 `local.properties` 写 `cmake.dir` 指向 CMake 3.31.6。

**装包并连 Mac 上的 Metro**：Metro 在 Mac 的 `src/mobile` 里跑 `npx expo start --dev-client --port 8081`，开好上面的隧道，然后：
1. 装包：`ssh winrel "C:/Users/tixxin/AppData/Local/Android/Sdk/platform-tools/adb.exe install -r E:/fm/src/mobile/android/app/build/outputs/apk/debug/app-debug.apk"`。
2. `adb reverse tcp:8081 tcp:18081`（用本地中转再加 `adb reverse tcp:8787 tcp:18787`），用完 `adb reverse --remove-all`。
3. 打开：`adb shell am start -a android.intent.action.VIEW -d "'exp+fuyu-mobile://expo-development-client/?url=http%3A%2F%2F127.0.0.1%3A8081'"`（外层双引号给 Mac 的 zsh，里层单引号给设备上的 shell）。第一次会弹开发菜单介绍，点 Continue。模拟器系统是英文，看到的是英文文案。

**开发包里打字的坑**：在弹窗（RN 的 `Modal`，例如「粘贴配对码」）的输入框里用 `adb shell input text`，按键会被 React Native 的开发快捷键截走：连按两下 R 会重载，还会开性能面板。重载后常红屏 `Cannot read property 'EventEmitter' of undefined`，这时 `adb shell am force-stop com.tixxin.fuyu.mobile` 再用上面的深链重开。长文本（配对码）先在系统设置的搜索框里打（`adb shell am start -a com.android.settings.action.SETTINGS_SEARCH`），`adb shell input keycombination 113 29` 全选、`113 31` 复制，再在 App 里点 Paste from clipboard。不在弹窗里的输入框（会话回复框）可以直接打字。开发包第一次要显示错误红屏时会跳到「显示在其他应用上层」的设置页，先 `adb shell appops set com.tixxin.fuyu.mobile SYSTEM_ALERT_WINDOW allow`。
