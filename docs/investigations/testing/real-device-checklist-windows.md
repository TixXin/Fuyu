# 真机验收清单（Windows）

汇总自 `docs/tasks/` 待用户验收任务，按功能模块分组，供 Windows 真机逐项核对（整理日期：2026-12-08，状态：进行中）。

## 岛窗口

- [x] [C135.3](/docs/tasks/C/C135.3.md) (#1276) 液态玻璃实时透出静止/动态背景不错位不拖影、展开态盖满不露边且不含岛自身内容、CPU/GPU 占用采样（静态采集增量约 0.1% 整机）、关系统「透明效果」退回纯色玻璃并显示灰字说明（2026-12-02，`0.3.15-beta.4`，win-realtest）
- [x] [C135.3](/docs/tasks/C/C135.3.md) (#1276) 透出窗口下浮屿截图与 `Win+Shift+S` 可见岛和面板（DXGI 桌面复制不可见已另开 C204.9 #1497）（2026-12-05，`0.3.16-beta.4`，C204.1）
- [ ] [C135.3](/docs/tasks/C/C135.3.md) (#1276) 拖岛经过不同窗口与正在播的视频实时画面不错位不拖影；展开动画、换页、消息弹出边缘不露边不闪，拖岛辅助线不进玻璃
- [ ] [C135.3](/docs/tasks/C/C135.3.md) (#1276) 100% 和 150% 两块屏之间拖动后对得上；锁屏解锁、弹一次 UAC 后 1–2 秒内恢复
- [ ] [C135.3](/docs/tasks/C/C135.3.md) (#1276) 全屏游戏或全屏视频时停止采集；OBS（WGC 方式）采集里岛仍可见（全部通过后将 `docs/architecture/platforms.md` 液态玻璃 Windows 格改为「已支持」）
- [x] [C145](/docs/tasks/C/C145.md) (#1087) 上下层快捷键默认未设且 VS Code `Ctrl+Alt+B` 不影响岛；收起态按键出退下提示、提示期再按取消、约 1.5 秒退下再按回最前；托盘卡片「在窗口下面」点击叫回且卡片不关；再次启动浮屿单实例唤回；展开态按键不出提示退下（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [C145](/docs/tasks/C/C145.md) (#1087) 补查从 0.3.11 升级保持默认未设、托盘原生菜单唤回及贴边收起态按键不出提示照常退下
- [x] [C209](/docs/tasks/0-archive/C/C209.md) 「最近用过的应用」列出前台应用（不含浮屿窗口）、点选加入名单触发「贴边并勿扰」与切走自动露出、改「只勿扰」不贴边仅收起面板、手输无 `.exe` 的 `notepad` 生效、清空名单后 CPU 与闲置基线一致（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [C209](/docs/tasks/0-archive/C/C209.md) 双屏：名单里的应用在另一块屏上时只勿扰不贴边
- [x] [C210](/docs/tasks/0-archive/C/C210.md) 设置「关于 › 帮助」中「在岛上显示小贴士」总开关默认开启、中英文文案齐全且切换生效；同一自然日最多出一条小贴士（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [C210](/docs/tasks/0-archive/C/C210.md) 新装或清掉 `fuyu-first-hints` 后展开收起 5 次，第 5 次收起出现「右键收起的岛…」，8 秒消失且当天不再出第二条；鼠标停在提示上不消失，移开后再等 8 秒消失
- [ ] [C210](/docs/tasks/0-archive/C/C210.md) 点提示上「不再显示小贴士」后「关于 › 帮助」开关变关、再开恢复；没设展开快捷键（第 25 次）点箭头打开快捷键页、「全屏和游戏」（第 40 次）打开行为页；英文界面默认宽岛上不被截断得看不懂
- [x] [D104](/docs/tasks/D/D104.md) (#835) 强杀浮屿 `msedgewebview2.exe --type=gpu-process` 后悬浮岛与剪贴板窗自动重载恢复不冻结，`webview-crashes.log` 追加 `gpu-process-exited ... reloaded`，设置页可见「崩溃诊断日志」入口（D100）（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [D167](/docs/tasks/D/D167.md) 多显示器不同缩放比例下启动新编 `fuyu.exe`，确认岛的 DPI 缩放、位置和清晰度正常
- [ ] [D167](/docs/tasks/D/D167.md) 打开选文件夹对话框和更新提示对话框，确认 Common-Controls v6 样式正常且不崩溃
- [ ] [G1.32](/docs/tasks/G/G1.32.md) (#693) 设置 → 位置的拖动说明在 Windows 上写 Alt（中英文）
- [ ] [G1.33](/docs/tasks/G/G1.33.md) (#725) 设置 → 外观 →「形态」在 Windows 上不显示「自动」（默认贴顶）
- [ ] [F39.6](/docs/tasks/0-archive/F/F39.6.md) (#299) 只开开发版时岛在中间；再开正式版几秒内开发版滑到左侧让位，关掉正式版后回到中间

## Agent

- [x] [A11](/docs/tasks/0-archive/A/A11.md) (#676) 对照项：现有 Antigravity CLI 会话点击聚焦目标窗口并记录 `%USERPROFILE%\.fuyu\agent-focus.log`（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [A11](/docs/tasks/0-archive/A/A11.md) (#676) `Antigravity IDE.exe` 2.x 单窗会话跳到对应窗口、IDE 与 2.0 同开时跳到 IDE、IDE 两个项目窗口跳对，并附 `agent-focus.log` 末几行（本机未装时可请 #646 报告人验证）
- [ ] [A19](/docs/tasks/A/A19.md) (#968) WorkBuddy（国内版 / WorkBuddy AI，均 `WorkBuddy.exe`，国内版协议 `workbuddy://`）开着时点非当前会话切前台并切到那条、不出「已切到窗口，请选会话」（日志 `app-link=sent`）；右键「跳到窗口」同效
- [ ] [A19](/docs/tasks/A/A19.md) (#968) WorkBuddy 关窗口收进托盘后点另一条会话唤出并停在那一条；完全退出后点会话启动并打开那一条
- [ ] [A19](/docs/tasks/A/A19.md) (#968) Claude 桌面版（A20，普通安装与 MSIX 安装各测）开两条以上 Code 会话，点非当前条切到那一条且不出提示（`app-link=sent`），岛上回话后再点同效；完全退出后点会话确认启动后停在该条还是首页
- [ ] [B47](/docs/tasks/0-archive/B/B47.md) (#179) 通用与设置页/回复标记核对（详见 [agent-harness-manual-tests.md](/docs/investigations/testing/agent-harness-manual-tests.md)）：开发版只读与无旧版提醒、显示哪些 Agent 开关、窄窗浅色、老设置迁移、回复标记迁移/写入/删段/软链与悬空软链/↩⋯✓ 识别、各家图标名称筛选跳转
- [ ] [B47](/docs/tasks/0-archive/B/B47.md) (#179) WorkBuddy & WorkBuddy AI 与 Antigravity（详见 [agent-harness-manual-tests.md](/docs/investigations/testing/agent-harness-manual-tests.md)）：WorkBuddy 钩子/审批/cmd 转义/退出判断/卡片进度与用量积分卡片；Antigravity 钩子/审批与 PEB 环回端口用量环（关闭退回 Cloud Code）
- [ ] [B47](/docs/tasks/0-archive/B/B47.md) (#179) DeepSeek Harness 与 opencode（详见 [agent-harness-manual-tests.md](/docs/investigations/testing/agent-harness-manual-tests.md)）：DSH 插件加载/余额卡片/11 种数据目录与镜像目录；opencode 2.3 与 1.19.x（TUI/桌面/服务/审批/插件反斜杠转义）
- [ ] [B47](/docs/tasks/0-archive/B/B47.md) (#179) Codex & Claude 桌面 App 及其他 CLI（详见 [agent-harness-manual-tests.md](/docs/investigations/testing/agent-harness-manual-tests.md)）：Claude Code 页 `cliSessionId` 对照、Store 版 Codex、Qoder / CodeBuddy / Qwen / TRAE / ZCode / Kimi / MiMo / Grok / Copilot / Droid 的 `.cmd`/`.ps1`/Git Bash 实测
- [ ] [B47](/docs/tasks/0-archive/B/B47.md) (#179) Linux SSH 远程实测（详见 [agent-harness-manual-tests.md](/docs/investigations/testing/agent-harness-manual-tests.md) B26/B35/B36）：远端 DSH、`$DSH_HOME`、大检查点、CentOS 7、`agy` 钩子与远程审批、远程回复标记与软链、远程 opencode 1.x/2.x
- [ ] [B60](/docs/tasks/B/B60.md) (#607) Claude 桌面版（普通与 MSIX）按 #607 5 步核实会话路径与 `spawnedFrom`、子会话挂父行下、展开收起与方向键、收起时子会话等确认父行有提示、父会话归档后子会话单独显示
- [x] [B82](/docs/tasks/B/B82.md) (#909) 设置 → AI Agent → 钩子与代理 开关 Cursor、移除/重装六条浮屿钩子并保留第三方钩子（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [x] [B82](/docs/tasks/B/B82.md) (#909) `beforeShellExecution` 弹「等你确认 · Shell」提醒卡（含命令/复制/去 Cursor）并回 `{"permission":"ask"}`，岛离线时脚本退出 0 回 `ask`（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [x] [B82](/docs/tasks/B/B82.md) (#909) 脚本触发 `running → completed → idle` 三态准确，Cursor 用量胶囊正常显示（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [B82](/docs/tasks/B/B82.md) (#909) 真实 Cursor Agent 发消息出模型胶囊，并点实时会话跳回 Cursor 窗口（双端完成后更新 `platforms.md`）
- [x] [B92](/docs/tasks/0-archive/B/B92.md) (#1232) 自动补装接管 `statusLine`、无原状态栏不报错、「全部移除」还原并保留用户设置与「全部重装」恢复（2026-11-27，winrel）
- [x] [B92](/docs/tasks/0-archive/B/B92.md) (#1232) B95 后 Git Bash 与 PowerShell 下 bash 语法原状态栏正常输出（中文与 `✓` 无空行），模拟输入正确转存 `claude-statusline.json`；过期胶囊点「修复」重装成功（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [B92](/docs/tasks/0-archive/B/B92.md) (#1232) 用真实 Claude 官方账号额度跑一轮确认 `claude-statusline.json` 真实转存更新（此前为模拟输入）
- [x] [C137.5](/docs/tasks/C/C137.5.md) (#1021) 深浅色岛三套样式五种状态、多会话三种堆叠与悬停列表切换、长消息卡内滚动到底不切页不收起、提醒 16 项设置联动与「恢复默认」、审批 `Ctrl+Alt+Y` / `Ctrl+Alt+N` 与按钮顺序切换（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [C137.5](/docs/tasks/C/C137.5.md) (#1021) 待 #1701（与划词翻译 `Ctrl+Alt+T` 冲突）修完复测审批「到终端」快捷键
- [ ] [C137.5](/docs/tasks/C/C137.5.md) (#1021) 系统开启减少动画 / 关闭动画效果时，列表和滚动条不淡入淡出

## 剪贴板

- [x] [C101.5](/docs/tasks/C/C101.5.md) (#654) 剪贴板窗口按 `F` 循环三档，`+`/`-`/`0` 缩放不进搜索框且 ↑↓ 换条回「适应」（#5、#23）（2026-12-07，`0.3.16-beta.10`，win-agy-6）
- [x] [C101.5](/docs/tasks/C/C101.5.md) (#654) 图片滚轮一格缩放步长合适、以指针为中心且不失焦（#6）（2026-12-07，`0.3.16-beta.10`，win-agy-6）
- [x] [C101.5](/docs/tasks/C/C101.5.md) (#654) 按住空格未进预览松开照旧关、移入预览松开留住且焦点在剪贴板窗；键盘 `F` 切出单屏中等/全屏尺寸正确；全屏时剪贴板窗在上层且 ↑↓ 换条跟随（#2/#3/#4 非点击部分）（2026-12-07，`0.3.16-beta.10`，win-agy-6）
- [x] [C101.5](/docs/tasks/C/C101.5.md) (#654) 前台全屏应用（浏览器 F11）下按快捷键剪贴板窗弹在最上层（#35）（2026-12-07，`0.3.16-beta.10`，win-agy-6）
- [ ] [C101.5](/docs/tasks/C/C101.5.md) (#654) 复测 #1749（D189）修完后点击预览不失焦/不关：点档位按钮、图钉钉住后空格不关（Esc/× 关）、拖动平移图片、全屏档点一下预览后剪贴板窗仍在上层（#1、#2 图钉、#4 点击、#9）
- [ ] [C101.5](/docs/tasks/C/C101.5.md) (#654) 复测 #1749（D189）修完后拖边和角改大小不失焦且重开记住大小、双击顶栏切换全屏与上次大小（#3 鼠标操作）
- [ ] [C101.5](/docs/tasks/C/C101.5.md) (#654) 复测 #1749（D189）修完后文字编辑：`Ctrl+E`/铅笔拿键盘可中文输入不关窗、`Ctrl+S` 保存回焦可撤销并标「已编辑」、`Ctrl+Enter` 仅粘贴这次到原程序、失焦关闭逻辑、全屏档编辑框遮挡体验（#10–#14）
- [ ] [C101.5](/docs/tasks/C/C101.5.md) (#654) 复测 #1749（D189）修完后图片编辑：`Ctrl+E`/「编辑图片」拿键盘不关窗；框/箭头/中文/马赛克/序号/裁剪回车/旋转/`Ctrl+Z` 分层撤销；`Ctrl+S` 更新缩略图与 OCR 且 6 秒撤销；`Ctrl+Shift+S` 另存新条；4K 耗时与 >10 MB 提示；15 秒删旧 png；失焦关窗（#25–#31）
- [ ] [C101.5](/docs/tasks/C/C101.5.md) (#654) 深浅色岛下文字编辑器「改这条」主按钮、文本框描边与动作面板选中配色（#33）；宽版右栏双击看原图且滚轮不缩放（#24 视觉复核）
- [ ] [C101.5](/docs/tasks/C/C101.5.md) (#654) 物理键盘按 `Win+V` 打开剪贴板窗口后，上述预览与编辑各项照常成立（#15）
- [ ] [C101.5](/docs/tasks/C/C101.5.md) (#654) 硬件与多屏项：精确式触控板捏合缩放不触发整页缩放（#7）；150% 缩放下 1:1 显示 100%（#8）；副屏、100%/150% 混缩放与侧边任务栏下中等/全屏尺寸及副屏快捷键弹出位置（#3、#34）
- [ ] [C129](/docs/tasks/C/C129.md) (#915) 列表行菜单落在面板内（C133）：剪贴板/文件中转/待办/Agent 最后一行点「⋯」菜单往上弹全在面板内、删除可点（顶边与底边吸附各测）；独立剪贴板窗最后一行悬停垃圾桶可删
- [ ] [C129](/docs/tasks/C/C129.md) (#915) 密钥默认打码（C133）：复制智谱 GLM API Key 与阿里云 `LTAI…` AccessKey ID，剪贴板默认打码显示前 4 字符加圆点、粘贴出来仍是原文
- [ ] [D104](/docs/tasks/D/D104.md) (#835) 剪贴板设「岛上页面」快捷键打开保持焦点、按 Esc 或再按快捷键收起后焦点归还外部窗口（D99 补剪贴板页）
- [ ] [D104](/docs/tasks/D/D104.md) (#835) 系统睡眠/现代待机唤醒后立即打开剪贴板连续复制多张大图与长文本无卡顿；改条目长备注后在空格预览与宽版详情栏查看完整多行，立即托盘退出重开不丢最后一次修改（D101）

## 消息

- [ ] [C112](/docs/tasks/C/C112.md) (#823) 发送含验证码的真实邮件（仅标题、仅正文各一封）与 QQ 系统通知：新消息横幅和自动展开面板出 `复制 <验证码>` 按钮，点击写入剪贴板、收起提醒、不误唤起客户端；QQ 列表悬停「复制内容」仅复制正文不唤起 QQ；右键横幅/到达卡复制消息文本
- [ ] [C112](/docs/tasks/C/C112.md) (#823) 真实邮件阅读页框选标题/发件人/正文段落，鼠标略移出岛边缘不丢选区与焦点，`Ctrl+C` 粘贴正常；工具栏「复制正文」复制纯文本；未选文字右键超链接「复制链接地址」；关闭「识别通知中的验证码」后阅读页胶囊条与横幅验证码按钮隐藏
- [ ] [C116](/docs/tasks/C/C116.md) (#843) 运行 `im_notification_probe --watch-seconds 30` 核对已装 7 家客户端（Telegram、Discord、WhatsApp、TIM、飞书、钉钉、企业微信）的真实 `AppUserModelId` 与任务栏闪烁命中
- [ ] [C116](/docs/tasks/C/C116.md) (#843) 设置 → 消息 → 即时通讯：已安装应用排在未安装前并带「已安装」标识、默认关闭；开启后展开「看过后从岛上去掉」与自绘弹窗说明
- [ ] [C116](/docs/tasks/C/C116.md) (#843) 真实收消息：发系统 Toast 客户端（含开启 Windows 通知的 Telegram）展示品牌图标 + 发送人 + 摘要；仅自绘闪任务栏兜底「有新提醒」，2 秒内伴随 Toast 到达原位合并升级不重复计数
- [ ] [C116](/docs/tasks/C/C116.md) (#843) 点击收起条预览、横幅或消息条目唤起已登录窗口（不双开登录框），切前台按设置清除；同时开 5 个以上来源时 350px 窄面板顶部来源栏横向滚动无溢出
- [ ] [C129](/docs/tasks/C/C129.md) (#915) 微信会话定位重试（C122）：托盘刚唤出加载列表时点提醒打开对应会话；目标会话在可视区下 3 秒内顶上来能打开否则仅唤出微信；已删会话超时不卡住
- [ ] [C129](/docs/tasks/C/C129.md) (#915) 收起条长消息点击区域（C124）：设「一行预览」，收短/中（30–40 字）/长（200–300 字）消息，变宽、最多四行长高与滚轮滚动正常，两端/下沿可点且紧邻桌面照常可点；悬停不消失移开补时收起；底边吸附往上长；侧边岛与贴边收起照旧单行省略
- [x] [D113](/docs/tasks/D/D113.md) (#1061) 「在真岛上试一下」三种方式弹出示例消息；微信下两行子开关显示与联动；「更多聊天软件」折叠内打开开关不跳走（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [D113](/docs/tasks/D/D113.md) (#1061) QQ / Telegram 等缺通知权限时来源行开关左侧出「授权」或「打开 Windows 通知设置」并能走通；登录真实微信核对两行子开关实际生效

## 音乐

- [ ] [C108](/docs/tasks/C/C108.md) (#792) 飞牛音乐桌面版（`xtMusic` / 网页应用）或未装 SMTC 插件的 `foobar2000` 播放歌曲，后台留暂停视频的 Edge/Chrome 标签页，确认岛上跳动波形、来源名正确并从窗口标题提取「歌名 - 歌手」匹配在线歌词
- [ ] [C108](/docs/tasks/C/C108.md) (#792) 设置 → 音乐 → 来源优先级点「添加音乐软件」，一键点选运行中程序或手输 `.exe` 加入列表、拖拽排序与移除
- [ ] [C129](/docs/tasks/C/C129.md) (#915) 酷狗本地歌词缓存（C127）：开「在线查找歌词」与「也查酷狗、QQ 音乐和网易云」，酷狗播歌缓存 `.krc` 后关酷狗断网，换其他播放器放同首歌出逐字歌词、放未缓存歌无歌词不卡；改 `KuGou.ini` `LyricPath` 仍可读；关开关后不读本地缓存；缓存目录文件数与修改时间未变
- [x] [D102](/docs/tasks/D/D102.md) (#821) 连续播放 10 分钟 `fuyu.exe` 整机 CPU 均值 0.171%（< 0.5%）、`NPSMSvc` 0.000%、线程数无上涨；收起闲置 10 分钟 0.165%（对比 D86 明显下降）；播放器 seek / 暂停继续 / 切歌 700 ms 内同步（2026-12-07，`0.3.16-beta.10`，win-agy-6）
- [ ] [D102](/docs/tasks/D/D102.md) (#821) 播放中插拔耳机或切换系统默认输出设备，1 秒内波形峰值、音量回调与设备连接提醒切到新设备且无卡死
- [ ] [D102](/docs/tasks/D/D102.md) (#821) 用真实播放器（Apple Music / QQ 音乐等）验证在线歌词 1 秒内同步及新歌封面延迟到达自动补齐
- [x] [E66.14](/docs/tasks/E/E66.14.md) (#1041) 换歌提示升级至 v1.3.1 后默认停留 3 秒且设置开关齐全；默认关闭「浏览器里播放的也提示」时浏览器静音 MediaSession 不弹卡（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [E66.14](/docs/tasks/E/E66.14.md) (#1041) 网易云音乐、QQ 音乐、酷狗、Spotify 放歌切歌验证名字、图标、封面卡片；播放软件在前台默认照常弹、开「播放软件在最前面时不提示」后不弹；开「浏览器里播放的也提示」后真实网页视频切歌弹卡

## 截图与翻译

- [ ] [C204.16](/docs/tasks/0-archive/C/C204.16.md) (#1560) 接两块不同缩放屏：两块屏各截一次图，选区窗口位置和画面都对
- [ ] [C204.16](/docs/tasks/0-archive/C/C204.16.md) (#1560) 截过一次后插拔一块屏再截按新布局重建；改其中一屏缩放再截画面不模糊不错位；测量双屏耗时填入 [screenshot-latency.md](/docs/investigations/performance/screenshot-latency.md)
- [x] [C204.17](/docs/tasks/0-archive/C/C204.17.md) (#1567) 仅中文识别器时「设置 → 截图 → 识别语言」提示文案、「打开语言设置」按钮跳 Windows「语言和区域」及首次英文 OCR 岛上一次性提示（第二次不再出）（2026-12-07，`0.3.16-beta.12`，win-agy-6）
- [x] [C204.17](/docs/tasks/0-archive/C/C204.17.md) (#1567) 装了英语 OCR 语言包的中文 Windows 上：英文段落不拆词不掉词，中文页和中英混排页中文行不变，结果记入 [screenshot-v5-acceptance.md](/docs/investigations/testing/screenshot-v5-acceptance.md)（2026-12-09，`0.3.17-beta.1`，win-orca）
- [x] [D104](/docs/tasks/D/D104.md) (#835) 翻译设「岛上页面」快捷键打开保持焦点并 Esc 归还（D99）；清空单条翻译热键立即释放与免密钥本机 Ollama 快捷翻译/划词翻译/改写（C110）；岛上和独立窗口打开/清空翻译页不往下跳（C123）（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [D104](/docs/tasks/D/D104.md) (#835) 清空单条翻译热键后重启浮屿确认仍保持未设置（C110 补重启确认）

## 同步

- [ ] [C113](/docs/tasks/C/C113.md) (#825) 旧版 `todos.json`（v1）、`clipboard-links.json`（v1）启动正常展示，改单条升 v2 其余 `updatedAt` 不变；`%APPDATA%\com.tixxin.fuyu\sync-device.json` 独立于 `.fuyu`；QQ/微信开关与 PrtSc 接管不进 `settings-sync-meta.json`
- [ ] [C113](/docs/tasks/C/C113.md) (#825) 与 Mac 同选 OneDrive / iCloud Drive / 坚果云同步盘 / Syncthing / SMB 子目录：验证首轮本地备份、按条 HLC 合并、设备列表、「在文件夹中显示」与「可选同步」分组；休眠唤醒、SMB 未挂载或 OneDrive 占位离线（`0x8007016A`）跳过本轮不误清
- [ ] [C113](/docs/tasks/C/C113.md) (#825) 双端开启「剪贴板收藏（仅文字）」（C95）按哈希合并与 `pinKey` 裁决；关闭「跳过隐私剪贴板内容」后从密码管理器复制带 `ExcludeClipboardContentFromMonitorProcessing` 条目并收藏，确认不上传且本机不被覆盖
- [ ] [C113](/docs/tasks/C/C113.md) (#825) 双端端到端加密（C94）：开启加密后远端 `devices/*/*.json` 变密文信封、另一端「待解锁」可用口令或 `FUYU-` 恢复密钥解锁合并；「复制恢复密钥」不进剪贴板历史、「保存恢复密钥文件」写下载目录、「修改口令」不重写设备文件、「关闭加密」与「重置远端」无损完成
- [ ] [C115](/docs/tasks/C/C115.md) (#842) 坚果云真实 WebDAV 第三方应用密码「测试连接」通过并与 Mac 双向合并待办/短语/书签，`sync-config.json` 无密码明文
- [ ] [C115](/docs/tasks/C/C115.md) (#842) 真实 Nextcloud 或群晖 WebDAV Server「测试连接」与双机合并；填错应用密码显示第三方应用密码引导，断网点「立即同步」提示「暂无法连接 WebDAV 服务器」且不丢本机数据

## 设置

- [x] [D150](/docs/tasks/0-archive/D/D150.md) 正式包「插件 › 运行诊断」顶部「浮屿自身」合计 CPU/内存与分组进程数（含 WebView2）与任务管理器私有工作集吻合；开关设置窗口验证多出 1 个渲染进程；「关于 › 帮助」浮屿占用一行显示数值并跳运行诊断（2026-12-07，`0.3.16-beta.9`，win-agy-6）
- [ ] [D150](/docs/tasks/0-archive/D/D150.md) 在 60 Hz 静默 `winrel` 上按 [idle-usage.md](/docs/investigations/performance/idle-usage.md) 同口径用设置读数复测收起闲置占用并更新页面参考数

## 插件

- [x] [E36](/docs/tasks/0-archive/E/E36.md) (#289) 正式包闲置内存（宿主 `node.exe` 私有工作集 37.8–38.0 MB < 40 MB 线）与冷启动（中位数 760 ms / 无干扰 688 ms，与 0.75 s 基线持平）（2026-12-07，`0.3.16-beta.10`，win-agy-6）
- [x] [E36](/docs/tasks/0-archive/E/E36.md) (#289) 第 2/3/5/6 阶段真岛核对：设置搜索、打包宿主/必需模块/计时器持久化/更新角标、脚手架生成与二分排查、已装 6 个官方 v3 插件深浅色展示（2026-12-07，`0.3.16-beta.10`，win-agy-6）
- [ ] [E36](/docs/tasks/0-archive/E/E36.md) (#289) 挪走本机 Node 测试断网/联网下载 `runtime/` 与重试、中途退出无残留；系统代理与错误 `HTTPS_PROXY` 检查更新表现（详见 [manual-checks.md](/docs/architecture/plugins/v3-progress/manual-checks.md)）
- [ ] [E36](/docs/tasks/0-archive/E/E36.md) (#289) 第 4 阶段服务替换与依赖等待（7 个接缝）、第 5 阶段手动安装 `.fuyu` 包与撤销名单
- [ ] [E36](/docs/tasks/0-archive/E/E36.md) (#289) 未装官方插件（`@fuyu/pomodoro`、`@fuyu/github-issues`）深浅色与功能验证、旧第 2 版数据迁移一次性提示与配置保留、本地接口令牌复制不进 Win+V 与浮屿剪贴板历史

## 怎么用

- 真机测过一项后把 `- [ ]` 改成 `- [x]`，并在行尾补上日期、版本和简短结果；测出问题另开任务或 issue。
- 本清单是执行工作表，对应任务文件仍保留作为跟踪条目；当某任务在 Windows 与 Mac 两份清单里的所有条目都已勾选后，执行 `pnpm tasks done <编号> --commit "<标题>"` 结单。
