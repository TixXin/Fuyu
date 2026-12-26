---
status: active
last_reviewed: 2026-12-23
---

# 重写验收清单：文件搜索（`file-search`）

范围：官方插件 `@fuyu/file-search` 1.3.7（`plugins/v3/official/file-search/`），加上宿主里直接影响它表现的几处（统一搜索、岛页什么时候卸掉、设置同步）。

- 依据是 `4fa8ad01f` 的代码和修复提交（插件目录最后一次改动是 `ca5d03328`）。只写现在是什么样，不写怎么重写。
- 「没核实」表示没在代码里找到确证。没有真机跑过，没有跑测试，没有联网。
- 「同步」指跨设备同步，「备份」指设置备份。
- 路径缩写：单写文件名（`host.ts`、`island.tsx` 等）指插件的 `src/`；`base/` = `packages/plugin-base/src/host/`，`app/` = `packages/plugin-base/src/app/`，`own:` = `packages/own-data-file/src/index.mjs`，`ui/` = `src/desktop/ui/`，`unit/` = `tests/unit/`。
- 效率类功能总表里的那一节：[3.13 文件搜索](../features/productivity.md)。

目录：[做什么](#1-做什么) · [设置](#2-设置) · [数据](#3-存哪些数据) · [搜什么](#4-搜什么怎么搜怎么排) · [界面](#5-看得到的行为) · [动文件和跑程序](#6-对结果能做什么会运行什么) · [出错时](#7-没装出错超时时怎么说) · [消息](#8-消息和横幅) · [中英文和系统](#9-中英文和两个系统) · [必须保住的规则](#10-必须保住的规则) · [接口](#11-数据和接口) · [测试](#12-能直接搬的测试) · [旧版的 bug](#13-旧版的-bug没改代码) · [和文档对不上](#14-和文档对不上的) · [没核实](#15-没核实的)

## 1. 做什么

按文件名找电脑里的文件和文件夹。Windows 靠 Everything（通过它的命令行工具 `es.exe`），Mac 靠 Spotlight（`mdfind`）。插件自己不建索引、不遍历磁盘；只有「最近文件」是自己读三个文件夹。只支持这两个系统（`package.json:54-57`）。

**入口**

- 岛页「文件搜索」/「File search」（`island.tsx:320-325`）。
- 命令「打开文件搜索」/「Open File search」，默认快捷键 `Ctrl+Alt+F`（`package.json:74-83`，`host.ts:292-296`）。浮屿不给打开岛页的接口时不登记这个命令。
- 统一搜索里的「文件」来源，触发词 `f`（`searchSource.ts:71-96`，`host.ts:232-239`）。
- 设置里的插件分节（`settings.tsx:197`）。

插件平时不跑：用到统一搜索或按快捷键才启动，闲置 15 分钟卸掉（`package.json:87-91`）。

## 2. 设置

改了马上生效，没有「保存」按钮。默认值 `model.ts:109-117`，读入校正 `model.ts:132-144`（类型不对或超出范围就用原来的值）。

| 键 | 界面上叫 | 默认 | 取值和校正 | 同步 |
|---|---|---|---|---|
| resultLimit | 结果数量上限 | 50 | 20、50、100（`model.ts:102`） | 跟 |
| showRecent | 输入前显示桌面、下载与文档的最近文件 | 开 | 开关 | 跟 |
| rememberQuery | 重新打开时保留上次搜索词 | 开 | 开关；关掉时立刻忘掉记着的词（`host.ts:179`） | 跟 |
| autoCollapse | 打开文件后自动收起悬浮岛 | 开 | 开关；只管本插件页面，统一搜索里打开文件总是收起（`island.tsx:99`，`ui/features/search/useSearchRun.ts:49-50`） | 跟 |
| macScope | Spotlight 搜索范围（只在 Mac 显示） | home | home、common、all（`model.ts:103`） | 跟 |
| everythingPath | Everything 路径（只在 Windows 显示） | 空 | 见下 | 不跟 |
| esPath | es.exe 路径（只在 Windows 显示） | 空 | 见下 | 不跟 |

**两个路径**（`model.ts:125-130`，`everything.ts:41-50`、`97-105`）

- 读入时删掉换行、制表符，去两头空格和一对双引号（资源管理器「复制为路径」带的那种），最长 1024 字。不展开 `%ProgramFiles%` 这类变量。
- 以 `.exe` 结尾：这个文件在就用它（文件名不限）。否则当文件夹，找里面的 `Everything.exe`、`Everything64.exe` 或 `es.exe`。
- 填了但找不到：设置页标黄，自动找到的那个顶上。
- 输入框在失焦或回车时保存（`settings.tsx:95-111`）。

**同步和备份**

- 插件没声明设置表单，浮屿把整份 `config.json` 抄进「已装插件名单」`fuyu-market-plugins`（`ui/features/updater/host/rosterMirror.mjs:35-40`），进设置备份、随「设置」类同步。
- 两个路径键的名字带 `path`，被当成本机专用去掉（`ui/utils/pluginConfigKeys.mjs:6-10`、`40-44`、`56-58`）。填过的话名单里只记「这两项要在本机设」；在还没装本插件的电脑上，横幅会列出来（`ui/windows/settings/PluginRosterBanners.tsx:105`、`150`）。
- 别的设备传来的设置不自动生效：用户点横幅按钮才写入；插件开着时会关一次再开（`ui/windows/settings/pluginRosterModel.ts:85-102`）。

**跟它有关、存在别处的**：岛页没有自己的默认高，用全局面板高（`ui/windows/island/pageSize.ts:10-18` 里没有它）；快捷键在插件详情里改。

## 3. 存哪些数据

**插件自己落盘的只有设置**：应用数据目录的 `plugins-v3/data/@fuyu/file-search/config.json`（`host.ts:35-36`、`63`），两格缩进的 JSON，字段就是上一节那 7 个。

- 读写走公共的 `own:`：先写临时文件再改名（`own:37-57`），另写 `config.json.bak`（`own:59-65`、`97`）；内容坏了改名 `config.json.bad-<毫秒>`，有备份用备份（`own:73-89`）；一时读不出就不写、每 15 秒再读（`own:4`、`100-134`）。
- 从没改过设置就没有这个文件。

**只在内存里**

| 东西 | 上限 | 插件被卸掉后 |
|---|---|---|
| 上次搜索词 | 200 字 | 经 `ctx.lifecycle` 快照带回来 |
| 打开过（含「打开所在文件夹」）的结果 | 8 条 | 快照带回来（`host.ts:78-116`、`223-227`） |
| 给出过的路径（只有这些能打开） | 500 条，丢最久的（`host.ts:38`、`125-135`） | 丢掉，只剩上面 8 条 |
| 安装进度 | 一份 | 丢掉 |

快照只在内存（`base/lifecycle.mjs:66`），浮屿一重启全没了。没有搜索历史。

**统一搜索另外存的**（不是插件存的）：在统一搜索里固定或打开过文件后，完整路径（超过 200 字截断）记在浮屿的 `fuyu-search-pins`、`fuyu-search-usage`，固定项还带文件名和所在文件夹；这两个键不备份、不同步（[存储键](../../contracts/storage-keys.md)）。

**卸载**：勾了删数据才删数据目录。

## 4. 搜什么、怎么搜、怎么排

### Windows（Everything）

- 每次查询起一个 `es.exe`，参数只有 `-n <上限+1> -cp 65001 <词…>`（`model.ts:191-194`）。按空白拆词，每个词开头的 `-`、`/` 去掉，免得变成 `es.exe` 的开关（`model.ts:184-189`）。只剩空词就不查（`everything.ts:146`）。只有找回统一搜索的固定项时另加 `-parent <所在文件夹>`（`model.ts:191-194`，`host.ts:202`）。
- **范围、排除、隐藏和系统文件、网络盘、移动盘、链接**：插件一个都不过滤、不指定，Everything 索引里有什么、怎么匹配就是什么。搜索语法就是 Everything 的（如 `报告 ext:pdf`、`*.psd`）。
- **排序**：不传排序参数，页面上的顺序就是 `es.exe` 输出的顺序；只去掉空行和重复路径（`model.ts:169-182`）。
- `es.exe` 按这个顺序试：设置里填的 → Everything 同目录 → `%LOCALAPPDATA%\Microsoft\WinGet\Links` → `WinGet\Packages\voidtools.Everything.Cli*` → `PATH`（`everything.ts:68-90`）。只有「找不到程序」才换下一个（`everything.ts:149-152`）。
- Everything 自动查找：`Program Files`、`Program Files (x86)`、`ProgramW6432`、`%LOCALAPPDATA%\Programs` 下的 `Everything`、`Everything 1.5a`、`Everything 1.5`（`everything.ts:6-8`、`35-39`、`52-62`）。

### Mac（Spotlight）

- `mdfind [-onlyin <目录>…] -name <整段输入>`（`model.ts:196-201`，`spotlight.ts:24-25`）。只按文件名。
- 范围（`spotlight.ts:6-13`）：`home` 用户目录（默认）；`common` 是桌面、下载、文档里存在的那几个，一个都没有退回用户目录；`all` 不带 `-onlyin`。
- 排除、隐藏文件、链接、外接盘和网络盘看 Spotlight 自己，插件不过滤。顺序是 `mdfind` 输出的顺序。

### 最近文件（两个系统都有，不经过 Everything / Spotlight）

- 只读用户目录下的 `Desktop`、`Downloads`、`Documents`，不进子文件夹（`recent.ts:8`、`12-14`）。文件和文件夹都算。
- 跳过 `.` 开头的、`desktop.ini`、`.DS_Store`、`.localized`、`thumbs.*db`（`recent.ts:6-7`、`36`）。不看 Windows 的隐藏、系统属性。
- 按修改时间取前 8 个（`recent.ts:55-56`，`host.ts:40`）。时间用 `statSync`，链接按它指向的东西算；断掉的链接、读不到的条目跳过；整个文件夹没权限就跳过它，不提示（`recent.ts:26-31`、`40-51`）。
- **大文件夹**：每个文件夹按系统给的列举顺序最多看 5000 项，超出的看不到（`recent.ts:9`、`34`）。全部同步读。
- 列表 = 本次打开过的（最近的在前）+ 扫到的，去重，共 8 条（`host.ts:137-150`）。关了开关就是空的。
- 只在页面取状态、改设置、安装进度变化时重扫（`host.ts:152-173`）。页面不另外刷新；岛收起 2 分钟或切到别的页面后页面卸掉，下次进来才重取（`ui/windows/island/panelAwake.ts:3`，`ui/windows/island/IslandPages.tsx:81-89`、`107-111`）。

### 时限和条数

| 场景 | 最多等 | 最多几条 | 代码 |
|---|---|---|---|
| 插件页面 | 4 秒 | 设置的 20/50/100 | `host.ts:37`、`212` |
| 统一搜索 | 先停 0.15 秒，再查 1.25 秒 | 6 | `host.ts:234`，`searchSource.ts:4-6` |
| 找回固定项 | 1.35 秒 | 在所在文件夹里最多 200 条 | `host.ts:41-42`、`197-207` |

到上限或超时就结束子进程；多读一行用来判断「还有更多」（`runLines.ts:45-69`，`everything.ts:134`）。超时但已经拿到一部分，就当正常结果显示。

### 统一搜索里的文件

- 至少 2 个字才问；排序号 70（`searchSource.ts:78-84`）。
- 分数：文件名或去掉扩展名后等于输入 0.85，以输入开头 0.7，其余 0.5（`searchSource.ts:51-58`）。只给拿到的前 6 个打分，不会为了找同名的多查。总排名还要加「用过的加分」、按路径小写去重（`ui/features/search/match.ts:150-174`）。
- 回车打开，不能在这里「打开所在文件夹」。右键菜单只有运行、固定、挪位置（`ui/features/search/SearchContextMenu.tsx:5-9`）。
- 固定项按标题和完整路径找回：先在所在文件夹里找一模一样的路径，找不到再按标题搜一次（`searchSource.ts:85-91`，`ui/features/search/host/registry.mjs:234-239`）。

## 5. 看得到的行为

**岛页**（`island.tsx:224-317`）

- 顶上：输入框（占位「搜索文件和文件夹…」）、有字时的清空按钮、设置按钮「文件搜索设置」（浮屿不给接口就没有）。
- 下面一排快捷筛选：PDF、文档、图片、笔记、表格，分别把输入框换成 `.pdf`、`.docx`、`.png`、`.md`、`.xlsx`（不是叠加），再点一次清空（`island.tsx:131-135`、`274-289`，`text.ts:103-109`）。
- 空输入：有最近文件显示「最近修改」加条数；没有显示「输入文件名关键字，或点击上方快捷筛选。」。这时就算没装 Everything 也不提示，要打了字才提示（`island.tsx:183-199`）。
- 打字后停 140 毫秒才查（`useFileSearch.ts:5`、`85-103`）。第一次没结果时写「正在搜索…」；改词重查时旧结果先留着。迟到的旧回应丢掉。
- 查完没有：「没有找到匹配的文件。」。超过上限：底下「已显示前 N 项 · 多输几个字可缩小范围」，右下角计数带 `+`。
- 每行：扩展名徽章（按类型分色，最多 4 个字母；没有扩展名或是文件夹画文件夹图标）、名字（整段输入是名字一部分时高亮）、所在文件夹（用户目录写成 `~`），悬停看完整路径（`island.tsx:140-176`，`model.ts:215-240`、`253-259`）。
- 底部：「↵ 打开」「Ctrl↵ 文件夹」（Mac「⌘↵ 访达」）「↑↓ 选择」（`island.tsx:293-313`）。
- 页面撑满高度，顶栏固定，只有列表滚，不显示滚动条（`styles.css:16-24`、`210-214`）。

**键盘**（`island.tsx:108-129`）

- ↑ ↓ 选择，首尾相接；鼠标移上去也改选中项。
- Enter 打开；Ctrl 或 ⌘ 加 Enter 打开所在文件夹。当前输入的新结果还没到时回车无效。
- 输入法选字时的按键一律不管。
- Esc：框里有字就清空（不让岛收起）；空框时交给浮屿。

**重新打开**

- 展开时光标自动进输入框（`island.tsx:82-90`）。
- 页面还没卸掉（收起不到 2 分钟）：原来的词、结果、选中项都在，和「保留搜索词」开关无关。
- 卸掉后：开了开关就从插件要回上次的词重新查（`island.tsx:65-80`）。

**设置页**（`settings.tsx:162-195`）

- 「搜索」组：引擎说明、范围（Mac）、数量上限。
- 「Everything 与 es.exe」组（只有 Windows）：两个路径框，下面写「正在用：…」或黄字；缺任一个（或正在装、装失败、没有 winget）时出现安装面板和「打开下载页」（`settings.tsx:118-151`）。
- 「显示与交互」组：三个开关。
- 操作失败在最下面显示原话。

## 6. 对结果能做什么、会运行什么

**结果上只有两个动作**（`model.ts:208-213`，`host.ts:217-229`）

| 动作 | Windows | Mac |
|---|---|---|
| 打开 | `explorer.exe <路径>` | `open <路径>` |
| 打开所在文件夹并选中 | `explorer.exe /select,<路径>` | `open -R <路径>` |

- 没有删除、移动、改名、复制路径、拖出、右键菜单。插件不改用户的任何文件。
- **打开就是系统默认动作**：搜到 `.exe`、`.bat`、`.msi`、快捷方式、`.app`，回车就运行，没有再确认。
- 只能打开本插件自己给出过的路径，别的回 `unknown-path`（`host.ts:218-220`）。
- 启动的程序与浮屿脱开，出错不管，一律当成功（`host.ts:48-53`）：文件已经不在也照样收起岛、记进「打开过」。
- 打开成功且开了自动收起就收起岛；失败在页面底部显示原话，岛不收（`island.tsx:97-106`）。

**另外会运行的**

| 什么时候 | 跑什么 |
|---|---|
| 每次查询 | `es.exe` / `mdfind` |
| 点「启动 Everything」、装完之后 | 找到的或用户填的 Everything 程序加 `-startup`，等 1.5 秒（`host.ts:242-249`） |
| 点「一键安装」 | `winget --version`，再 `winget install …`（见下节） |
| 点「打开下载页」 | 浏览器开 `https://www.voidtools.com/downloads/`（`host.ts:43`、`285-290`） |
| 点命令行旁的「复制」 | 只把那行命令放进剪贴板（`notice.tsx:15-35`） |

环境变量 `FUYU_FILE_SEARCH_DRY_RUN=1` 时打开、启动都不真跑（`host.ts:49`，测试用）。

## 7. 没装、出错、超时时怎么说

**打了字以后页面中间的提示**（`notice.tsx:49-136`，判断在 `everything.ts:107-136`、`spotlight.ts:26-39`）

| 情况 | 中文 | 英文 | 按钮 |
|---|---|---|---|
| 没有 es.exe，也找不到 Everything | Windows 上的快速文件搜索要用 Everything（voidtools 出品，免费）。下面灰字「Everything Lite 版不能给其他程序用，请换成完整版。」 | Fast file search on Windows uses Everything (free, by voidtools). / Everything Lite does not work with other apps; install the full version. | 一键安装、打开下载页、重新搜索 |
| 有 Everything，没有 es.exe | 浮屿通过 Everything 的命令行工具 es.exe 来搜索，它需要另外安装。 | Fuyu talks to Everything through its command-line tool es.exe, which is installed separately. | 同上 |
| es.exe 退出码 8 | Everything 已安装，但没有在运行。 | Everything is installed but not running. | 启动 Everything（找得到它的程序才有；点了显示「正在启动 Everything…」）、重新搜索 |
| 超时且一条没拿到 | 搜索出错 / 搜索太久没有结果，换个长一点的名字试试。 | Search failed / Search took too long. Try a longer name. | 重新搜索 |
| 别的非 0 退出 | 搜索出错，下面是标准错误的前 400 字；没有就 `es.exe exit N` / `mdfind exit N` | Search failed + 原话 | 重新搜索 |
| Mac 上找不到 `mdfind`，或别的系统 | 文件搜索支持 Windows（Everything）和 macOS（Spotlight）。 | File search works on Windows (Everything) and macOS (Spotlight). | 无 |
| 叫插件本身就失败 | 搜索出错，页面底部另有英文原话 | 同左 | 重新搜索 |

**一键安装**（只在 Windows，`winget.ts`，`host.ts:253-283`）

- 只装缺的：Everything（`voidtools.Everything`）、es（`voidtools.Everything.Cli`）。「缺 es」指上面列的固定位置和用户填的都没有，只在 `PATH` 里也算缺。
- 命令带 `--exact --source winget --silent --accept-package-agreements --accept-source-agreements --disable-interactivity`（`winget.ts:42-55`），也就是替用户接受协议。浮屿不提权，Everything 的安装程序自己弹一次管理员授权。
- winget 先叫 `winget`，不行再叫 `%LOCALAPPDATA%\Microsoft\WindowsApps\winget.exe`（`winget.ts:36-40`）。探测限 20 秒，每个包限 10 分钟。
- 进度：「正在查找 winget…」→「正在安装 Everything（1/2）… 弹出管理员授权时点「是」。」→「正在安装 es.exe（2/2）…」→「正在启动 Everything…」→「装好了。还是找不到的话，在设置里填 Everything 的路径。」。装好后搜索页自动再查一次。
- 正在装时按钮变灰；同时只跑一个；一步失败后面的不装。
- 退出码 0、`0x8A150061`、`0x8A15002B`、`0x8A15010D` 算成功（`winget.ts:15`、`66-75`）。

失败时写「安装没有完成：原因」，下面是 winget 最后一句有内容的话（最多 200 字）和「winget 退出码 0x…」，按钮变「重新安装」；搜索页还列出可复制的终端命令（`install.tsx:52-58`，`notice.tsx:37-47`，`text.ts:77-92`、`170-185`）。

| 原因 | 中文 |
|---|---|
| 取消授权（`0x8A15010C`，或 `0x8A150006` 且最后一句带 1223） | 取消了管理员授权。 |
| `0x8A150006` 其余 | 安装程序没有运行完。 |
| `0x8A150019` | 这一步需要管理员权限。 |
| `0x8A150107` | 连不上网络。 |
| `0x8A150008` | 下载失败，检查网络后再试。 |
| `0x8A150011` | 下载的文件校验没通过，稍后再试。 |
| `0x8A150010`、`14`、`17` | winget 里找不到这个软件包，或没有适合这台电脑的安装包。 |
| `0x8A15000B`、`0F`、`15` | winget 的软件源暂时不可用，稍后再试或改用下载页。 |
| `0x8A15010F` | 系统或单位的策略禁止安装。 |
| `0x8A150101`、`102`、`103`、`111` | 另一个安装正在进行或文件被占用，稍后再试。 |
| `0x8A150109`、`10A`、`10B` | 需要重启电脑才能装完。 |
| `0x8A150002` | winget 版本太旧，在 Microsoft Store 里更新「应用安装程序」后再试。 |
| 超时 | 安装超过 10 分钟还没结束。 |
| 其他 | winget 报错。 |

没有 winget 时只显示：「这台电脑上没有 winget。打开下载页，先下载安装 Everything，再下载 ES（命令行工具），把 es.exe 放进 Everything 的安装目录。」

**设置文件有问题**（`own:6-15`、`73-145`，`host.ts:63-72`）

| 情况 | 表现 |
|---|---|
| 一时读不出 | 按默认值显示和运行，原文件不动，每 15 秒再读，读到就恢复；期间改设置会被拒绝：「原来保存的内容刚才读不出来，所以这次没有保存，原来的内容没有动。请再试一次。」 |
| 内容坏了 | 改名留底，有 `.bak` 用备份，没有就默认值 |
| 写不进去 | 内存里的设置不变，设置页显示原话 |

**已经删掉的文件**：索引还没更新时照样列出；打开时不检查（见第 6 节）。**没权限的文件**：列不列看 Everything / Spotlight；打开失败浮屿不知道。

## 8. 消息和横幅

没有。插件不依赖 `messages`，不发提醒和系统通知（`package.json:63-69`）。出错都写在自己的页面里。

## 9. 中英文和两个系统

- 语言跟浮屿界面语言，切换后开着的页面马上变；`zh` 开头算中文，其余英文；老浮屿跟系统（`locale.ts:10-58`，`text.ts:188-196`）。
- 中英文有区别的地方：

| 处 | 中文 | 英文 |
|---|---|---|
| 最近列表标题 | 最近修改 | Recent files |
| common 范围 | 桌面与文档 | Desktop & Docs |
| 最近文件开关 | 输入前显示桌面、下载与文档的最近文件 | Show recent files before typing |
| 保留词开关 | 重新打开时保留上次搜索词 | Remember the last search |
| 行为组标题 | 显示与交互 | Behavior |
| Windows 引擎说明 | Windows 上通过 Everything（es.exe）实时检索。 | Powered by Everything (es.exe) on Windows. |
| 只在 PATH 里找不到 es 时 | 没找到 es.exe，搜索时会再到 PATH 里找。 | es.exe was not found; searches will also try PATH. |

- winget、es、mdfind 返回的原话不翻译；`unknown-path` 这类内部错误码原样显示。

| | Windows | Mac |
|---|---|---|
| 引擎 | Everything + `es.exe`，要另装 | 系统自带 `mdfind` |
| 搜索范围设置 | 没有 | 用户目录 / 桌面与文档 / 全盘 |
| 语法 | Everything 语法 | 整段按文件名 |
| 路径设置、一键安装、启动引擎 | 有 | 没有 |
| 打开所在文件夹 | 资源管理器；Ctrl+Enter | 访达；⌘+Enter（代码两个系统都认 Ctrl 和 ⌘） |

页面按浏览器标识判断是不是 Mac（`island.tsx:12-14`），插件后台按 `process.platform`（`model.ts:155-159`）。

## 10. 必须保住的规则

每条是修过的问题（第 9 条是按反馈补的），括号里是提交号。

1. 文件很多的文件夹里，刚下载的文件也要进「最近文件」：按修改时间比，不能只看按名字排前面的几十个（53cf94043；`recent.ts:9`、`34`、`55-56`）。
2. 改了搜索词、新结果还没到时按回车，不能打开上一个词的结果（3f123304a；`model.ts:242-251`，`island.tsx:119`）。
3. 输入法选字时按回车只确认文字，不能打开文件（700ec0c54；`island.tsx:109`）。
4. 固定在统一搜索里的文件，浮屿重启后要能打开（11e4d4664；`ui/features/search/host/registry.mjs:234-239`）。
5. 同名文件很多、名字只有一个字的固定项也要能找回：按完整路径找，不受「至少 2 个字」限制（01597c0f7；`host.ts:197-207`，`searchSource.ts:86-87`，`app/remote-seam-specs.mjs:74`）。
6. 设置文件一时读不出或损坏时，不能丢掉用户填的 Everything 路径：读不出不写，坏了留底、从备份恢复（ca5d03328；`host.ts:63-72`，`own:73-98`）。
7. 保存要整份换上；写失败要让用户看到，内存里的设置不能先改（b1d0c30bd；`host.ts:175-182`，`own:37-57`）。
8. 浮屿自己为了同步名单读这份设置时，不能改名、写或删它（06b17e1bd）。
9. Everything 装在别的盘、用便携版、winget 没建好 `es.exe` 链接时都要能用（8a5eb58e3；`everything.ts:41-90`）。
10. 快捷键和「打开」命令要在插件休眠后第一次就打开页面，岛关着时岛临时出来（e64ef80be）。
11. 从统一搜索里运行「打开文件搜索」这类开页面的命令，岛不能跟着收起（7aae17190）。
12. 界面语言跟浮屿的设置走，不跟系统（0e82db6b2）。
13. 页面撑满面板高度、顶栏固定、不出现滚动条和双重滚动（fea234f0b）。
14. 声明的最低浮屿版本要属实（现在 0.3.18-beta.1），不能装上后起不来（95a5233ed；`package.json:19-21`）。

不是修 bug、但有测试守着的两条安全约束：用户打的字不能变成 `es.exe` 的开关（`model.ts:184-189`）；界面只能让插件打开它给出过的路径（`host.ts:218-220`）。

## 11. 数据和接口

| 项 | 内容 |
|---|---|
| 插件 id、岛页 id、搜索来源 id | 都是 `@fuyu/file-search` |
| 命令 | `open` |
| 注入 | 全是可选：`island`、`settings`、`search.sources`（`package.json:63-69`） |
| 接入点 | `island.page/v1`、`settings.section/v1`；接缝 `search.sources` |
| 联网声明 | `www.voidtools.com`（只在用户点下载页时由浏览器打开，插件不发请求） |
| 界面调插件 | `getState`、`setSettings`、`recent`、`search`、`lastQuery`、`open`、`reveal`、`startEverything`、`openDownload`、`install`（`model.ts:86-97`；`recent` 页面没在用） |
| 插件推给界面 | `state`：设置、引擎、最近文件、上次的词、用户目录、时间戳、两个程序实际用的路径、安装进度（`model.ts:75-84`）；界面只收时间戳不更早的 |
| 搜索回应 | `{ query, status, backend, hits[{path,name,folder}], truncated, canStart, message }`，status 为 ok、no-everything、not-running、no-es、unsupported、error（`model.ts:3`、`16-24`）。输入超过 200 字截断，换行制表符变空格（`model.ts:150-153`） |
| 搜索来源项 | `id` = 完整路径，另有标题、所在文件夹、图标、分数、去重键 |

没有第 2 版对应物，不用迁移（`plugin_kernel/v2_migration.rs` 和 `plugins/index.json` 里都没有）。

## 12. 能直接搬的测试

`unit/plugin/c67-file-search.test.mjs`：`es.exe` 结果对应哪种提示（`:21`）、输入变不成开关（`:39`）、打开和定位的命令（`:46`）、查找 Everything（`:56`）、超过条数就停、程序不存在（`:70`）、统一搜索条数和分数（`:85`）。

`unit/plugin/c193-file-search-install.test.mjs`：自定义路径（`:27`、`:43`）、winget 包目录（`:52`）、设置页的路径状态（`:60`）、旧设置和带引号的路径（`:78`）、winget 参数（`:93`）、退出码（`:105`）、失败详情取哪句（`:127`）、安装步骤（`:160`、`:180`、`:187`、`:200`）。

别处：

- `unit/plugin/official-finders.test.mjs:21`（挤满的文件夹）、`:33`（回车只开当前词的结果）。
- `unit/tools/search-host-reload.test.mjs:79`、`:86`、`:99`（固定项）；`unit/tools/search-host.test.mjs:125`。
- `unit/plugin/stateful-hibernate.test.mjs:77`（卸掉后搜索词还在）。
- `unit/plugin/official-plugins-datadir.test.mjs:71-79`（保存设置）；`unit/plugin/builtin-seam-tiers.test.mjs:141`、`:170`（打包后能接进统一搜索，跑在工作线程）。

样例数据：`plugins/v3/official/file-search/shots/sample.ts`。

没有找到：界面回归页；Mac 搜索（超时、出错、范围）的用例；设置读不出或坏了的用例；输入法回车的用例。

## 13. 旧版的 bug（没改代码）

按代码推出来的，没有复现过。

1. **「最近修改」里的文件点了报 `unknown-path`。** 能打开的路径只记最近 500 个，最近文件是页面打开时记的。之后打字查了很多次（默认一次最多 50 个，十来个不同的词就够），清空回到最近列表回车，它们已经被挤掉了（`host.ts:125-135`、`148`、`218-220`）。
2. **搜到的文件夹当文件画。** 搜索结果从不带「是文件夹」的标记（`model.ts:178`）：名字带点的文件夹（`v1.2`、`Foo.app`）在页面上是扩展名徽章；统一搜索里所有搜到的文件夹都是文件图标（`searchSource.ts:65`）。反过来，没有扩展名的文件（`LICENSE`、`.gitignore`）画成文件夹（`model.ts:228-231`）。
3. **删掉的文件一直排在最近列表最上面**，点了什么都不发生、岛照样收起（`host.ts:142`、`221-227`）。
4. **Windows 上桌面或文档被 OneDrive 接管、下载文件夹搬到别的盘时，最近文件读的还是用户目录下那三个**，新文件看不到（`recent.ts:13`）。
5. **隐藏文件会出现在最近列表**：只按名字过滤。开着一个 Word 文档时它旁边的 `~$…docx` 锁文件会排在最前（`recent.ts:36`）。
6. **要回来的上次搜索词没有被选中。** 代码在填字之前就调了全选，接着打字是拼在旧词后面（`island.tsx:69-73`）。
7. **清空搜索框后过一阵再进来，旧词又回来了**：空框不通知插件，插件记的还是最后查过的那个（`useFileSearch.ts:77-82`，`host.ts:209-213`；页面要卸掉过）。
8. **统一搜索里几乎每敲一下都起一次 `es.exe` / `mdfind`。** 插件跑在工作线程时，接缝没把取消信号传给它，`signal?.aborted` 永远是假；过时的结果只是被丢掉（`app/remote-seam-specs.mjs:74`，`searchSource.ts:88-90`）。
9. **`es.exe` 因为权限之类启动失败时显示「没有找到匹配的文件。」**：进程出错且不是「找不到」时退出码为空，被当成功（`runLines.ts:73-75`，`everything.ts:128-135`）。
10. **路径超过 200 字的文件**：统一搜索把它的 id 截到 200 字，固定后重启按完整路径找不回，只能靠按标题再搜的前 6 个；前 200 字一样的几个文件只列一个（`ui/features/search/host/spec.mjs:24`、`118`，`registry.mjs:188`）。
11. **Mac 上固定项所在文件夹的子目录里同名超过 200 个时可能找不回**：`-onlyin` 连子目录一起搜，只看前 200 个（`host.ts:203`）。
12. **「桌面与文档」范围其实还包括下载**（`text.ts:46`、`139`，`recent.ts:8`，`spotlight.ts:8-10`）。
13. **Everything 装在别处、`es.exe` 只在 `PATH` 里时**，搜索是好的，设置页却写「没找到 Everything。」并给「一键安装」，点了会再装一份（`everything.ts:103`，`host.ts:253-260`，`settings.tsx:121-122`）。

另外几处是现在的取舍，重写时要决定留不留：

- 超时时拿到的部分结果当完整的显示，不带 `+`，最后一条可能是没读完的半个路径（`runLines.ts:33`，`everything.ts:123-134`）。
- 回车直接运行可执行文件，不确认。
- 统一搜索只看引擎给的前 6 个，同名的排在后面就看不到。
- 「最近文件」每个文件夹超过 5000 项后仍会漏。
- 结果不能复制路径。

和上一批清单里常见问题对照：岛页不等第一份状态、出错行总会画，没有「整页空白」；设置页第一份状态取失败时默默显示默认值（`useFileSearch.ts:31-39`）。

## 14. 和文档对不上的

- 插件 `CHANGELOG.md` 1.2.0 说统一搜索「输入停下 0.15 秒才去查」：实际每次提问都会查（第 13 节第 8 条）。
- `README.md` 说输入前列出「最近修改的文件」：打开过的会排在前面，不管它在哪个文件夹、什么时候改的。
- `README.md` 说没装时搜索页里有「一键安装」：要先打字才出现。
- `README.md` 说「不保存搜索记录」：插件确实不存；在统一搜索里打开或固定过的文件路径由浮屿存着。
- [效率类功能](../features/productivity.md) 3.13 说「最多等 4 秒」：统一搜索里是 1.25 秒。

## 15. 没核实的

1. 整份清单没有真机跑过，没有跑测试。
2. `es.exe` 默认按什么顺序输出、默认匹配文件名还是整条路径；`mdfind` 的顺序、对隐藏文件和外接盘网络盘的处理。
3. 以引号开头的词（如 `"-export-csv`）不会被剥掉开头的横线（`model.ts:187`），`es.exe` 怎么解析带引号的参数没查；这个开关能写文件，重写时要确认。带空格的引号短语会不会按短语搜也没查。
4. Everything 1.5a 默认用带名字的实例，插件会找它的目录但不给 `es.exe` 传 `-instance`，是否会一直报「没有在运行」。
5. `!` 开头的文件名按 Everything 语法是「排除」，这种文件固定后能否找回。
6. 路径里有逗号时 `explorer.exe` 能否正确打开和定位；路径已不存在时资源管理器开出什么。
7. 插件闲置卸掉时页面还开着的情况（要岛一直展开超过 15 分钟）：旧结果回车按代码会报 `unknown-path`，没确认这时插件会不会被卸。
8. 插件卸掉或浮屿刚启动时点固定项，搜索来源是否赶得及注册。
9. 插件不在工作线程、直接跑在主宿主里时，固定项的路径传不到插件（`ui/features/search/host/index.mjs:155-159` 丢了 `id`）；正常安装是否会走到这条路没查。
10. Mac 上读桌面、下载、文档是否弹系统授权；关了 Spotlight 索引时页面显示什么（按代码多半是「没有找到匹配的文件。」）。
11. 岛整个关掉、只用侧边翼时页面和快捷键的表现（只看了 e64ef80be 的提交说明）。
12. 同步过来的设置写进本机时和本机两个路径怎么合并（按 `planConfig` 只写传来的键，没读宿主写文件那一步）。
