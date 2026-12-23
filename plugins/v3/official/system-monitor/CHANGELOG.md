# 更新记录 · Changelog

## 1.4.3

- 收起条看不见时（岛贴边隐藏、展开着别的页、屏幕休眠），不再按收起条的节奏采样，只留曲线要的那点；露出来马上刷新，网速先显示上次的数，约 0.6 秒后换成新的。从浮屿 0.4.1-beta.3 起有效，更早的版本里照旧。
- 修复：侧边翼开着时关掉灵动岛，插件仍一直按收起条的节奏采样。

- While nobody can see the collapsed bar (the island is tucked away or showing another page, or the displays are asleep), the plugin no longer samples at the bar's pace and only records what the charts need. It refreshes as soon as the bar is back; network speed shows the last figure first and the new one about 0.6 seconds later. Works from Fuyu 0.4.1-beta.3; earlier versions behave as before.
- Fixed: with a side wing open, turning the island off left the plugin sampling at the collapsed bar's pace.

## 1.4.2

- Mac 上后台少起很多系统程序：监控页关着、收起条没开时，每分钟从 36 次降到 4 次；收起条用默认设置时从约 50 次降到 34 次。网速和电量改向浮屿要，不再运行 `netstat` 和 `pmset`（更旧的浮屿照旧运行）；页关着时 GPU 曲线改为 15 秒记一次；没有地方显示内存时不再读内存。
- Mac 上收起条的系统盘剩余空间不再每 30 秒运行一次 `osascript`：平时直接读系统文件接口，每 5 分钟或剩余空间变化超过 1 GB 时才重新核对可清除空间。显示的口径不变。

- On Mac, far fewer system programs are started in the background: with the page closed and no collapsed bar, 4 a minute instead of 36; with the default collapsed bar, 34 instead of about 50. Network speed and battery now come from Fuyu instead of `netstat` and `pmset` (older Fuyu versions keep using them), the GPU chart is recorded every 15 seconds while the page is closed, and memory is not read when nothing shows it.
- On Mac, system disk free space on the collapsed bar no longer runs `osascript` every 30 seconds: it reads the filesystem directly and checks purgeable space again every 5 minutes or after a change of more than 1 GB. The figure still matches System Settings.

## 1.4.1

- Windows 上收起条显示网速、电池电量，或后台记录网速和 GPU 曲线时，不再常驻 PowerShell 进程（约 60–120 MB 内存）：这两样改向浮屿自己要，要浮屿 0.3.17 或更新的版本，更旧的浮屿照旧用 PowerShell。网速只算真实网卡，开着 VPN 时不再把同一份流量算两遍。清单因此多了一项「读系统状态」权限。

- On Windows, showing network speed or battery on the collapsed bar, or recording network and GPU charts in the background, no longer keeps a PowerShell process running (about 60–120 MB of memory): both readings now come from Fuyu itself. This needs Fuyu 0.3.17 or later; older versions keep using PowerShell. Network speed counts physical adapters only, so traffic through a VPN is no longer counted twice. The manifest now asks for permission to read system state.

## 1.4.0

- 收起条可以显示系统盘剩余空间和电池电量：在设置里分别勾选「收起条显示系统盘剩余空间」「收起条显示电池电量」（均默认关）。系统盘剩余按各平台系统设置的口径计量（Windows 按二进制读取系统盘且不启动 PowerShell，macOS 按十进制读取系统卷可用空间、含可清除空间），剩不到 15% 变黄、不到 5% 变红；电量复用已有电池读数，低电量时变黄/变红，没有电池的台式机自动不显示。

- The collapsed bar can now show system disk free space and battery level: tick "Show system disk free space on collapsed bar" and/or "Show battery level on collapsed bar" in settings (both off by default). Disk free space matches each OS's system settings (binary units on Windows without starting PowerShell; decimal units including purgeable space on macOS) and turns yellow below 15% free and red below 5%; battery reuses the existing reading, turns yellow/red when low while unplugged, and stays hidden on desktops without a battery.

## 1.3.2

- 岛、侧边翼和设置窗口全关时停止采样，15 秒后退掉 Windows 的 PowerShell 采样助手（macOS 同步停止全部后台命令）；勾了「后台记录网速和 GPU 曲线」的照旧记录。重新打开显示时立刻同步出 CPU 与内存首帧，避免长时间空白。

- Stop sampling when the island, side wings and settings are all closed, and exit the Windows PowerShell helper 15 seconds later (all macOS background commands stop too); background recording of network and GPU keeps running if you ticked it. Reopening publishes an immediate CPU and memory reading so the view never stays blank while slow sensors warm up.

## 1.3.1

- 岛上子组件改传 `ctx.host` 而非 Cordis `ctx` Proxy，避免 React 检查组件 props 时触发 `without inject` 报错。

- Pass `ctx.host` instead of the Cordis `ctx` proxy as a React prop to island subcomponents so React prop inspection never triggers a `without inject` error.

## 1.3.0

- 修好 Windows 上 CPU 温度一直显示 28°C：插件读的是主板温区，很多台式机上它是写死的固定值。现在开着 LibreHardwareMonitor 或 OpenHardwareMonitor 时优先读它们的 CPU 真实温度；只有主板温区时，读数 5 分钟一动不动、CPU 占用却明显在变，就认定是假值不再显示（记住它，重启后也不显示），温区读数一变就恢复。
- 收起条可以显示显存占用：在设置里勾「收起条显示显存占用」（默认关），收起条多一格 `显存 4.8G`，悬停看「已用 / 总量」，快满时变黄变红。NVIDIA 显卡读 nvidia-smi；其他显卡要常驻一个 PowerShell 进程；Mac 上显示 GPU 占用的共享内存。

- Fixed CPU temperature stuck at 28°C on Windows: the plugin read the motherboard thermal zone, which many desktops report as a fixed placeholder. It now reads the real CPU sensor from LibreHardwareMonitor or OpenHardwareMonitor while one is running; with only the thermal zone, a reading that stays exactly the same for 5 minutes while CPU usage clearly changes is treated as fake and hidden (remembered across restarts), and comes back as soon as the zone reading changes.
- The collapsed bar can show VRAM usage: tick "Show VRAM usage on collapsed bar" (off by default) to add a `VRAM 4.8G` cell; hover for used / total, and it turns yellow and red when nearly full. NVIDIA cards are read through nvidia-smi; other cards keep a PowerShell process running; on a Mac it shows the shared memory the GPU uses.

## 1.2.0

- 收起条可以显示上下行网速：在设置里勾「收起条显示网速」（默认关），收起条多一格 `↓1.2M ↑35K`，单位随速率在 B、K、M、G 之间自动换，悬停看完整速率。按「收起条刷新间隔」更新；第一次读数出来之前不显示这一格。Windows 上读网速要常驻一个 PowerShell 进程（约 60–120 MB 内存），关掉这一项且没有别的需要时 60 秒后退出。

- Windows 上「最占 CPU 的程序」一列显示程序图标了：以前取图标时整批程序名被当成一个名字，所以每行都只有首字母。

- The collapsed bar can show download and upload speed: tick "Show network speed on collapsed bar" in settings (off by default) to add a `↓1.2M ↑35K` cell whose units switch between B, K, M and G with the speed; hover for the full rates. It updates at the collapsed bar's refresh interval and stays hidden until the first reading arrives. On Windows, reading the speed keeps a PowerShell process running (about 60–120 MB of memory); it exits 60 seconds after nothing else needs it.
- On Windows the top programs list now shows program icons: the icon lookup used to treat the whole batch of program names as a single name, so every row showed only an initial.

## 1.1.3

- 界面语言改跟浮屿的 设置 → 通用 → 界面语言 走，不再跟系统语言；在设置里切换后，已打开的页面不用重启就跟着变。浮屿 0.3.14 以前的版本照旧按系统语言显示。

- The interface language now follows Fuyu's Settings → General → Interface language instead of the system language, and open pages switch as soon as you change it. Fuyu versions before 0.3.14 keep using the system language.

## 1.1.2

- Mac 上 GPU 一行显示「共享 已用 / 总量」：Apple 芯片的显卡和系统共用内存，总量是系统内存，不是独立显存。
- 修好一处偶发的错位：两次读数恰好同一毫秒时，曲线记的是前一次，页面显示的是后一次。

- On a Mac the GPU line shows "Shared used / total": Apple GPUs share system memory, so the total is the system memory, not dedicated VRAM.
- Fixed an occasional mismatch: when two readings landed in the same millisecond, the chart kept the earlier one while the page showed the later one.

## 1.1.1

- 图标换成和浮屿设置一致的风格：浅底色加同色线条。
- 市场页补上截图：岛上页面和收起条。
- 说明改成一句话；怎么读数、用到哪些系统程序写在 README 里。
- 补了搜索关键词，在市场里搜「任务管理器」「性能」「网速」也能找到。

- New icon in the same style as Fuyu's settings: a tinted tile with a line glyph in the same color.
- The market page gets screenshots: the island page and the collapsed bar.
- The description is now one sentence; how the readings are taken and which system programs run are in the README.
- Search keywords added, so "task manager", "performance" or "network speed" find it in the market.

## 1.1.0

补回第 2 版系统监控的功能，Windows 和 Mac 都能用。

- 页面不再画成一块块卡片，直接画在岛上：CPU 环、5 分钟曲线和每个核心的柱；GPU 环、曲线和各引擎（Windows）；内存环；上下行网速和曲线；电池；已运行时间。
- 最占 CPU 或内存的程序：同名进程合并，可切换排序；Windows 上有程序图标，Mac 上显示首字；一键打开任务管理器（Mac 上是活动监视器）。面板高了多显示几个，最多 10 个。
- 面板窄于 600 像素时排成一栏，程序列表在下面；设置里可以固定一栏或两栏。
- 收起条最多四项：CPU、内存、CPU 温度、GPU 温度，偏高变黄、过高变红；点收起条打开监控页（需要浮屿支持）。
- 曲线在后台一直记录 CPU（Mac 上还有网速和 GPU），关掉监控页也不清空，再打开就有最近 5 分钟。
- 新设置：排版、收起条显示 CPU 温度和 GPU 温度、后台记录网速和 GPU 曲线（这三项只在 Windows 上出现）。原来的「采样间隔」改叫「收起条刷新间隔」，监控页开着时固定每秒刷新。
- Mac 上的内存读数改为和活动监视器一致（不再把缓存算作已用）。
- 为了读到这些数据，插件会运行系统自带的程序（见 README「用到的系统程序」），安装时会显示「会运行程序」。
- 岛的页头按钮有了中英文标题。

Brings back the features of the version 2 system monitor, on Windows and Mac.

- The page is drawn on the island instead of in cards: CPU ring, 5-minute chart and per-core bars; GPU ring, chart and engines (Windows); memory ring; download and upload speed with charts; battery; uptime.
- The busiest programs by CPU or memory, with processes of the same name merged; Windows shows program icons, Mac the first letter; a button opens Task Manager (Activity Monitor on Mac). A taller panel shows more of them, up to 10.
- Below 600 pixels wide the page goes to one column with the programs underneath; the layout can be fixed in the settings.
- The collapsed bar shows up to four readings: CPU, memory, CPU temperature and GPU temperature, yellow when high and red when very high; clicking it opens the page (when Fuyu supports it).
- The charts keep recording CPU in the background (and network and GPU on Mac), and closing the page no longer clears them, so reopening it shows the last 5 minutes.
- New settings: layout, CPU and GPU temperature on the collapsed bar, and recording network and GPU charts in the background (these three on Windows only). "Sampling interval" is now "Collapsed bar refresh interval": the page always refreshes every second.
- Memory on Mac now matches Activity Monitor (cached files no longer count as used).
- To read all this the plugin runs built-in system programs (see "System programs it runs" in the README); installing it shows "runs programs".
- The island header button has a title in Chinese and English.

## 1.0.0

第 3 版的第一个版本：CPU 总占用和每核负载、内存、运行时间，收起条显示 CPU 和内存。

First version for plugin platform 3: total and per-core CPU, memory and uptime, with CPU and memory on the collapsed bar.
