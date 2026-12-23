# 系统监控 · System monitor

`@fuyu/system-monitor` · 浮屿官方插件 · Windows / macOS

在岛上看电脑忙不忙：CPU、GPU、内存、网速、电池，还有最占资源的程序。

## 装好后在哪里

- **岛的展开页**：页头多出「系统监控」。
- **收起条**：CPU 和内存的占用率，可以再加 CPU 温度、GPU 温度、显存占用、上下行网速、系统盘剩余空间和电池电量；偏高（或电量/磁盘空间偏低）变黄、过高（或过低）变红。
- **设置 → 插件 → 系统监控**：插件的设置。

## 页面上有什么

| 一块 | 内容 | Windows | Mac |
|---|---|---|---|
| CPU | 总占用的环、最近 5 分钟的曲线、每个核心一根柱，型号和核数 | 有，另有 CPU 温度（开着 LibreHardwareMonitor / OpenHardwareMonitor 时读真实传感器，否则读主板温区） | 有，没有温度 |
| GPU | 占用的环和曲线 | 各引擎（3D、复制、解码、编码）；NVIDIA 显卡另有温度、显存、功耗 | 只有占用和共享内存（Apple 芯片的显卡和系统共用内存，显示「共享 已用 / 系统内存总量」） |
| 内存 | 已用 / 总量、环和进度条 | 有 | 有，和活动监视器的算法一致 |
| 网速 | 下载、上传和各自的曲线 | 有 | 有 |
| 电池 | 电量、是否在充电 | 有电池时 | 有电池时 |
| 程序 | 最占 CPU 或内存的程序，同名进程合并，可以切换排序 | 有图标，按钮打开任务管理器 | 显示首字，按钮打开活动监视器 |

读不到的块（比如台式机没有电池、Mac 没有 GPU 各引擎）不显示。面板宽于 600 像素时排两栏，程序列表在右边；更窄时排一栏，程序在下面。面板越高，程序显示得越多（最多 10 个）。鼠标停在曲线上能看到最近 5 分钟的平均和最高。

Mac 的程序 CPU 占用来自系统的 `ps`，是一段时间的平均，比 Windows 任务管理器的瞬时值平滑一点。

## 设置

- **排版**：自动（默认，窄时一栏）、一栏、两栏。
- **后台记录网速和 GPU 曲线**（只在 Windows 上出现）：默认关。插件一直每 5 秒记一次 CPU（Mac 上还有网速，GPU 每 15 秒一次），打开监控页就有最近 5 分钟的曲线，关页也不清空。Windows 上勾上这项后，页关着时也记录网速和 GPU（GPU 要 NVIDIA 显卡）；不勾时这两条曲线从打开页面开始画。
- **在收起条显示实时指标**：默认开。下面可以分别勾选 CPU（默认开）、内存（默认开）、CPU 温度、GPU 温度（这两项只在 Windows 上出现，GPU 温度要 NVIDIA 显卡）、显存占用（默认关，显示成 `4.8G`，悬停看「已用 / 总量」；Mac 上是 GPU 占用的共享内存）、网速（默认关，显示成 `↓1.2M ↑35K`，悬停看完整速率）、系统盘剩余空间（默认关，显示成 `94.1G`，悬停看「可用 / 共」；Windows 按二进制计量，Mac 按十进制计量并与系统设置一致）、电池电量（默认关，显示成 `86%` 或 `⚡86%`，悬停看充电状态；没有电池的台式机自动不显示）。
- **收起条刷新间隔**：1、2（默认）、5 或 10 秒。监控页开着时固定每秒刷新。

改完点「保存设置」。

收起条读数什么时候变色：

| 读数 | 偏高（黄） | 过高（红） |
|---|---|---|
| CPU 占用 | 70% | 90% |
| 内存占用 | 80% | 92% |
| CPU 温度 | 75°C | 90°C |
| GPU 温度 | 75°C | 87°C |
| 显存占用（有总量时） | 80% | 92% |
| 系统盘已用占比 | 85% | 95% |
| 电池电量（未充电时） | ≤ 20% | ≤ 10% |

CPU 温度：很多台式机主板的温区是写死的固定值（常见约 28°C），不跟负载变。插件发现温区读数 5 分钟一动不动、而这期间 CPU 占用变化超过 25 个百分点时，就认定它是假值、不再显示，并记住这个值，下次启动直接不显示；温区读数一变就恢复。想看真实 CPU 温度，开着 [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) 或 OpenHardwareMonitor 即可，插件会优先读它们的 CPU Package / Tctl 温度。

## 开销

- 岛或侧边翼开着、监控页关着、收起条没开或看不见时（岛贴边隐藏、展开着别的页、屏幕休眠；浮屿 0.4.1-beta.3 起），插件每 5 秒记一次 CPU 给曲线用：Windows 上不运行任何程序（勾了后台记录网速和 GPU 时除外），Mac 上每 15 秒运行一次 `ioreg` 记 GPU，网速向浮屿要。
- 岛、侧边翼等窗口全关时停止采样，15 秒后退掉 Windows 上的 PowerShell 助手（Mac 上什么都不再运行）；勾了后台记录网速和 GPU 时照旧记录。重新打开时立刻出 CPU 和内存。
- 只在收起条看 CPU、内存、网速、电池电量和系统盘剩余：Windows 上不运行任何程序（网速和电量向浮屿要，系统盘直接走系统文件接口），Mac 上网速和电量同样向浮屿要，只有收起条勾了内存时每次刷新运行一次 `vm_stat`，GPU 曲线每 15 秒运行一次 `ioreg`，系统盘每 30 秒读一次系统文件接口、约每 5 分钟运行一次 `osascript` 核对可清除空间。
- 监控页开着时每秒读一次；程序列表 3 秒、GPU 2 秒、电池 10 秒、系统盘 30 秒。
- Windows 上监控页开着，或收起条显示着 CPU 温度、非 NVIDIA 显卡的显存时，会常驻一个 PowerShell 进程（约 60–120 MB 内存）；都不需要时 60 秒后自己退出，窗口全关时 15 秒后退出，停用插件时立刻结束。浮屿 0.3.17 以前的版本不提供网速和电量，在那些版本上读这两样也要它。

## 用到的系统程序

插件读这些数据要运行系统自带的程序，所以安装时会显示「会运行程序」。程序和参数都写死在插件里，不经过命令行解释器，不带你输入的内容，不联网，也不需要管理员权限。

| 平台 | 程序 | 用来做什么 | 什么时候运行 |
|---|---|---|---|
| Windows | `powershell.exe`（系统自带） | 程序列表和图标、CPU 温度（含读 LibreHardwareMonitor / OpenHardwareMonitor 的传感器，没开时 5 分钟才再找一次）、GPU 各引擎和显存，以及打开任务管理器；浮屿 0.3.17 以前的版本上还读网速和电池 | 需要时常驻，空闲 60 秒退出 |
| Windows | `nvidia-smi`（NVIDIA 驱动自带，找不到就不用） | GPU 名称、占用、温度、显存、功耗 | 监控页开着或收起条勾了 GPU 温度、显存时 2 秒一次；勾了后台记录时页关着 5 秒一次 |
| Mac | `vm_stat` | 内存已用 | 监控页开着每秒，收起条勾了内存时按收起条刷新间隔 |
| Mac | `netstat -ibn` | 网速 | 只在不提供网速的旧版浮屿上：监控页开着每秒，关着 5 秒一次；收起条勾了网速时按收起条刷新间隔 |
| Mac | `ps` | 程序列表 | 监控页开着 3 秒一次 |
| Mac | `pmset -g batt` | 电池 | 只在不提供电量的旧版浮屿上：监控页开着或收起条勾了电池电量时 10 秒一次 |
| Mac | `osascript`（降级 `df -k /`） | 系统盘可用与总容量（和系统设置一致，含可清除空间） | 收起条勾了系统盘剩余空间时约 5 分钟一次，剩余空间变化超过 1 GB 时提前 |
| Mac | `ioreg` | GPU 占用和已用显存 | 监控页开着或收起条勾了显存时 2 秒一次，否则 15 秒一次 |
| Mac | `open -b com.apple.ActivityMonitor` | 打开活动监视器 | 点按钮时 |

读到的数据只在岛上显示，不发到任何地方；设置只保存在本机的插件数据目录里。

---

## English

`@fuyu/system-monitor` · Official Fuyu plugin · Windows / macOS

See how busy your computer is, on the island: CPU, GPU, memory, network, battery, and the programs using the most.

### Where it shows up

- **Island page**: a "System monitor" button in the island header.
- **Collapsed bar**: CPU and memory usage, optionally CPU and GPU temperature, VRAM usage, download / upload speed, system disk free space and battery level; yellow when high (or low for battery / disk space), red when critical.
- **Settings → Plugins → System monitor**: the plugin's settings.

### What the page shows

| Part | What | Windows | Mac |
|---|---|---|---|
| CPU | Usage ring, 5-minute chart, one bar per core, model and core count | Yes, plus CPU temperature (from LibreHardwareMonitor / OpenHardwareMonitor's real sensor while one is running, otherwise the motherboard thermal zone) | Yes, no temperature |
| GPU | Usage ring and chart | Engines (3D, copy, decode, encode); NVIDIA cards also show temperature, VRAM and power | Usage and used graphics memory only (Apple silicon) |
| Memory | Used / total, ring and bar | Yes | Yes, counted the same way as Activity Monitor |
| Network | Download and upload with charts | Yes | Yes |
| Battery | Charge and whether it is charging | When there is a battery | When there is a battery |
| Programs | The busiest programs by CPU or memory, processes of the same name merged | With icons; the button opens Task Manager | First letter; the button opens Activity Monitor |

Parts it can't read (no battery on a desktop, no GPU engines on a Mac) are left out. Wider than 600 pixels, the page has two columns with the programs on the right; narrower, one column with the programs underneath. A taller panel shows more programs (up to 10). Hover over a chart for the 5-minute average and peak.

On Mac, a program's CPU comes from the system's `ps` and is averaged over a short time, so it is a little smoother than Task Manager's instant figure.

### Settings

- **Layout**: auto (default, one column when narrow), one column, two columns.
- **Record network and GPU charts in the background** (Windows only): off by default. The plugin always records CPU every 5 seconds (on Mac also network, and GPU every 15 seconds), so the page opens with the last 5 minutes and closing it keeps them. On Windows, tick this to record network and GPU while the page is closed too (GPU needs an NVIDIA card). Unticked, those two charts start when the page opens.
- **Show live metrics on collapsed bar**: on by default, with CPU (on), memory (on), CPU temperature and GPU temperature (Windows only; GPU temperature needs an NVIDIA card), VRAM usage (off by default, shown as `4.8G`; hover for used / total; on a Mac it is the shared memory the GPU uses), network speed (off by default, shown as `↓1.2M ↑35K`; hover for the full rates), system disk free space (off by default, shown as `94.1G`; hover for free / total; binary units on Windows, decimal units matching System Settings on Mac), and battery level (off by default, shown as `86%` or `⚡86%`; hover for charging state; hidden on desktops without a battery).
- **Collapsed bar refresh interval**: 1, 2 (default), 5 or 10 seconds. The page always refreshes every second.

Click "Save settings" when you're done.

When the collapsed bar changes color:

| Reading | High (yellow) | Very high (red) |
|---|---|---|
| CPU usage | 70% | 90% |
| Memory usage | 80% | 92% |
| CPU temperature | 75°C | 90°C |
| GPU temperature | 75°C | 87°C |
| VRAM usage (when the total is known) | 80% | 92% |
| System disk used share | 85% | 95% |
| Battery level (when not charging) | ≤ 20% | ≤ 10% |

CPU temperature: on many desktops the motherboard thermal zone is a fixed placeholder (often about 28°C) that never follows the load. When the zone reading stays exactly the same for 5 minutes while CPU usage moves by more than 25 points, the plugin treats it as fake, stops showing it and remembers the value so it stays hidden after a restart; it comes back as soon as the zone reading changes. For the real CPU temperature, keep [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) or OpenHardwareMonitor running: the plugin reads its CPU Package / Tctl sensor first.

### Cost

- With the island or a side wing open, the page closed and nothing on the collapsed bar, or a bar nobody can see (island tucked away or showing another page, displays asleep; from Fuyu 0.4.1-beta.3), the plugin records CPU every 5 seconds for the charts: no programs run on Windows (unless network and GPU background recording is on); on Mac, one `ioreg` every 15 seconds for the GPU chart, with network speed coming from Fuyu.
- With every window closed, sampling stops and the Windows PowerShell helper exits 15 seconds later (on Mac, nothing runs); recording continues if network and GPU background recording is on. Reopening shows CPU and memory right away.
- CPU, memory, network speed, battery and system disk free space on the collapsed bar only: no programs run on Windows (network speed and battery come from Fuyu; disk space uses the OS filesystem API directly); on Mac, network speed and battery also come from Fuyu, `vm_stat` runs once per refresh only when memory is on the bar, `ioreg` runs every 15 seconds for the GPU chart, and disk space is read from the filesystem every 30 seconds with one `osascript` about every 5 minutes to check purgeable space.
- With the page open: every second; programs every 3 seconds, GPU every 2, battery every 10, disk every 30.
- On Windows, one PowerShell process (about 60–120 MB of memory) stays running while the page is open, CPU temperature is shown on the collapsed bar, or VRAM is shown without an NVIDIA card; it exits 60 seconds after none of them needs it, 15 seconds after every window closes, and right away when the plugin is turned off. Fuyu versions before 0.3.17 do not provide network speed and battery, so reading those needs it there too.

### System programs it runs

To read these figures the plugin runs programs that come with the system, so installing it shows "runs programs". The programs and their arguments are fixed in the plugin: no shell, nothing you type, no network access, no administrator rights.

| Platform | Program | What for | When |
|---|---|---|---|
| Windows | `powershell.exe` (built in) | Programs and their icons, CPU temperature (including LibreHardwareMonitor / OpenHardwareMonitor sensors, looked for again every 5 minutes when neither is running), GPU engines and VRAM, and opening Task Manager; also network and battery on Fuyu versions before 0.3.17 | Kept running while needed, exits after 60 idle seconds |
| Windows | `nvidia-smi` (comes with the NVIDIA driver; skipped if missing) | GPU name, usage, temperature, VRAM and power | Every 2 seconds while the page is open or GPU temperature or VRAM is on the collapsed bar; every 5 seconds with the page closed when background recording is on |
| Mac | `vm_stat` | Memory used | Every second with the page open; at the collapsed bar's refresh interval when memory is on the bar |
| Mac | `netstat -ibn` | Network speed | Only on older Fuyu versions that do not provide it: every second with the page open, every 5 seconds when closed; at the collapsed bar's refresh interval when network speed is on the bar |
| Mac | `ps` | Programs | Every 3 seconds with the page open |
| Mac | `pmset -g batt` | Battery | Only on older Fuyu versions that do not provide it: every 10 seconds while the page is open or battery is on the collapsed bar |
| Mac | `osascript` (fallback `df -k /`) | System disk free and total space (matching System Settings, including purgeable space) | About every 5 minutes while disk free space is on the collapsed bar, sooner after a change of more than 1 GB |
| Mac | `ioreg` | GPU usage and used graphics memory | Every 2 seconds with the page open or VRAM on the collapsed bar, otherwise every 15 seconds |
| Mac | `open -b com.apple.ActivityMonitor` | Open Activity Monitor | When you click the button |

What it reads is shown only on the island and sent nowhere; settings stay in the plugin's data folder on your computer.

---

## 给开发者 · For developers

- 插槽：`island.page/v1`、`island.collapsed/v1`（带 `opens`，点收起项打开页面）、`settings.section/v1`
- 宿主部分在 `src/host/`（取数、调度、曲线），页面在 `src/ui/`；接口和配置在 `src/protocol.ts`，文案在 `src/text.ts`。
- 用到的 Node 接口：`child_process`、`fs`、`os`、`path`，构建时自动在清单里声明。
- 在本目录 `pnpm build` 构建、`pnpm dev` 调试；写插件看[插件文档](https://github.com/TixXin/fuyu/blob/main/docs/plugins/README.md)。
