# Rust 目录地图（src-tauri/src/）

`src-tauri/src/` 下每个模块管什么、子文件怎么分、有哪些命令和事件、Mac 上换成哪个文件。这份是用来查的：动一个模块前搜它那一行（`grep -n "<模块名>" docs/architecture/src-tauri-map.md`），不用整份读。写法规则在 [src-tauri/AGENTS.md](../../src-tauri/AGENTS.md)，两处说法不一致时以它为准；工作区里的独立 crate（`src-tauri/crates/`）也写在那里。

新增、移动、删除模块，或模块的职责、命令变了，在同一提交里改这里。

```text
src-tauri/src/
├── main.rs                  # 只调用 fuyu_lib::run()
├── lib.rs                   # 只有 mod 声明和 run()：插件、setup、托盘、collect_commands!（汇总各模块的 tauri_commands!）
├── tray.rs                  # 托盘图标与事件：左键、右键都开关托盘卡片（tray_menu/），卡片窗口打不开时才弹原生精简菜单（显示 / 隐藏岛屿、设置、退出），文字跟随岛屿语言（命令 set_tray_language）；Mac 菜单栏图标跟随水母画风（命令 set_tray_mark，位图由 tray_mark.rs 核对尺寸后当模板图用，并存进数据目录的 tray-mark.bin 供下次启动直接用）
├── tray_menu/               # 托盘卡片（C99.2）：窗口 tray-menu 的创建、显示、失焦关闭（window.rs），弹出位置的纯函数（place.rs），命令 tray_menu_state / tray_menu_action / tray_menu_resize；岛交来的插件命令列表（commands.rs，命令 tray_menu_set_commands）；岛的右键菜单也借这个窗口显示（island_menu.rs，命令 island_menu_open / island_menu_rows / island_menu_action）；Mac 上的面板在 macos/tray_panel.rs
├── tray_mark.rs             # 只在 macOS 上编译：菜单栏用的单色模板图，按 docs/assets/logo/menubar-template.svg 的水母剪影在代码里画
├── tray_visibility.rs       # 托盘 / 菜单栏图标显示与否（tray-icon.json，建托盘时页面还没加载所以放原生侧）；隐藏后再次打开浮屿时显示岛并打开设置
├── taskbar_host/            # 把窗口挂到 Win11 任务栏上（C154）：窗口所有者设成任务栏、加 NOACTIVATE | TOOLWINDOW；岛的预留槽位另由一个透明原生占位窗口（win32/taskbar_slot.rs）挂在任务栏上，岛的窗口挂在占位窗口下面（dock.rs，每 500ms 跟随任务栏位置、自动隐藏、全屏和 Explorer 重启，发 taskbar-dock-changed）；空白区域和排位的纯计算在 layout.rs，读任务栏在 snapshot.rs；命令 get_taskbar_layout / taskbar_dock / taskbar_undock；Mac 上是 unsupported.rs
├── taskbar_lyrics/          # 任务栏歌词条窗口 taskbar-lyrics（C154.3）：命令 set_taskbar_lyrics（只在 Win11 建、关时取下并销毁）/ show_taskbar_lyrics（不抢焦点地显示或隐藏）；挂任务栏走 taskbar_host；Mac 上是 unsupported.rs
├── island/                  # 主窗口：命令、窗口状态、几何计算、毛玻璃、鼠标穿透（banner_hit.rs：新消息横幅的可点区域；hover_report.rs：悬停和横幅悬停的变化只报一次，窗口滑动时不报、隐藏时报离开，D142）、贴边动画
├── side_dock/               # 屏幕左右侧边翼（C182）：按需创建、定位、显示隐藏窗口 side-left / side-right（`?window=side&edge=left|right`），按显示器外侧边摆放、避开多屏拼接边（geometry.rs），轮询光标发 side-dock-hover，转发 side-dock-open-page / side-dock-preview；命令 sync_side_dock / set_side_dock_geometry / set_side_dock_visible / focus_side_dock / request_side_dock_page / preview_side_dock；玻璃（glass.rs：Mac 上 glass_macos.rs 挂原生玻璃，命令 sync_side_dock_glass；Windows 借 island::glass_capture 透出窗口，命令 start_side_dock_glass_capture / set_side_dock_glass_capture_options）
├── wallpaper/               # 读各显示器的桌面壁纸给岛的背景用（get_wallpapers，thumbnail.rs 缩成 JPEG），变了发 wallpaper-changed；Mac 上是 unsupported.rs
├── todos/                   # 待办与每日笔记：todos.json 持久化、从旧版 localStorage 迁移、命令与插件/本地接口读写
├── agent_approval/          # 在岛上审批（B6 第 2 期）：127.0.0.1 上的审批端点（标准库 TcpListener，挂起时能发现 Agent 断开）、按会话排队、等待上限、agent-approval.json；监听可以停下再绑回（`pause` / `resume`）；开发版只听自己的端口，在正式数据目录写 `agent-approval.lane-<编号>.json` 报地址、停下时删掉（lane_file.rs），不接手正式版的端口、不改正式版的文件，钩子脚本先试正式版再试 lane 文件
├── agent_status/            # AI 代理状态：快照、运行标记、各家代理的钩子安装和会话读取，harness.rs 的 HARNESSES 登记 19 家（Codex、Claude Code、WorkBuddy、Antigravity、DeepSeek Harness、opencode、Qoder、CodeBuddy、Qwen Code、TRAE、TRAE CN、ZCode、Kimi Code、MiMo、Grok、Copilot、Droid、pi、Cursor），每家一个 `<名>.rs`，点会话跳窗口在 focus.rs 和 `*_focus.rs`，SSH 远程在 `remote_*.rs`；harnesses/*.json 是照抄 Claude Code 钩子的兼容代理（Qoder、CodeBuddy、Qwen Code）的描述，build.rs 生成 compat_harnesses.rs 再 include!；cost/ 是 Claude Code、Codex 的花费估算（B100.5，读本地 JSONL 日志，单价用编入的 prices.json，每天从 LiteLLM 更新一次存数据目录的 agent-prices.json，命令 get_agent_cost）；hooks/ 为编入二进制的 hook 脚本；sound_packs.rs 为导入的音效包（应用数据目录的 sound-packs/）；session_files.rs 为会话列表要读的会话文件：按目录树缓存，树没变（platform::tree_watch，Windows 的 FindFirstChangeNotificationW、Mac 的 FSEvents，只认新建、删除、改名）就沿用上次的列表、只重取时间窗口内文件的修改时间，每 10 秒兜底全列（B103）
│                            #   reply_marker.rs：可选的回复状态标记（B9），增删 CLAUDE.md 里岛屿自己的那段说明、识别回复末行的标记
├── phone_push/              # 手机推送（Bark）：设备 Key 凭据存取、发送推送、锁屏与空闲时间查询命令
├── claude_usage/            # 用量环（内置插件 claude-usage）：可选的「直接向 Anthropic 查询」只读 Claude Code 凭据、经 http(s) 代理（插件配置 → HTTPS_PROXY → 系统代理：Windows 注册表、macOS `scutil --proxy`，从不直连）请求 oauth/usage，后台轮询与退避（background.rs 把轮询登记成插件的后台 poller，关掉插件就停）；结果由 agent_status 的 get_agent_usage 合并（source.rs 为取数与解析）；plan.rs 是 GLM、Kimi 的用量和 Key（命令 get_plan_usage、set_plan_key、has_plan_key、get_plan_key；GLM 的 Key 带平台 bigmodel / z.ai）；cli.rs 经本机 Claude Code 的 get_usage 取额度，cached.rs 读 ~/.claude.json 里缓存的额度，fallback.rs 是数据过期时的补查（间隔 15 分钟起、失败退避）；relay.rs 是中转站余额（OpenRouter、New API，Key 存凭据管理器，命令 set_relay_key / get_relay_key，B100.5）；其他代理的用量：antigravity.rs、cursor.rs、workbuddy.rs、dsh.rs（命令 get_antigravity_usage、get_cursor_usage，WorkBuddy、DeepSeek Harness 和中转站经 get_hover_usage）
├── ssh_tunnel/              # SSH 代理隧道（第 3 版内置插件 ssh-tunnel，background.rs 把本地代理探测和反向隧道登记成后台 tunnels，关掉插件就停）：ssh-tunnels.json（config.rs），每台主机一条常驻 ssh -R、作业对象、退避重连（tunnel.rs），服务器端口占用检查，本地代理端口自动检测（local_proxy.rs）
├── cc_connect/              # cc-connect 手机连接（第 3 版内置插件 cc-connect，background.rs 把看护线程登记成后台 runner，关掉插件就停）：找程序（插件设置 → 正在运行 → PATH → 岛下载的 → C/D 盘 Program Files，locate.rs）、下载并核对发布包（install.rs）、只读会话列表（chats.rs）、检查机器人 token（bots.rs）、往 config.toml 追加项目（config_file.rs）、飞书扫码（feishu.rs）、看护岛启动的 cc-connect（runner.rs）、经 cc-connect send 发消息；本机命令在 local.rs；远程一侧经 SSH 在服务器上查状态、发消息、安装、重启（remote.rs、remote_install.rs、remote_run.rs，脚本片段在 script.rs）、加项目（remote_project/）、飞书扫码（remote_feishu/）；agents.rs 是 cc-connect 能接的 7 家代理和本机、远程的探测
├── system/                  # 开机自启（注册表；从 MSIX 包启动时改用 StartupTask，msix.rs 判断是不是商店版，D116；startup_command.rs 解析 Run 值、`--autostart` 参数和任务管理器的 StartupApproved 标记，D140）、更新代理与配置、待办 Markdown 导出；update_runtime.rs 为跨窗口更新状态与互斥，update_notifications.rs 为更新系统通知与白名单诊断，update_channel.rs 是更新渠道的检查、下载、安装，download_mirrors.rs 是 GitHub 下载镜像；update_backup/ 是升级前的自动备份（家目录的 backups/，最多留 3 份，命令 update_backup_create / update_backup_list / update_backup_restore，D58）；proxy/ 是网络代理（手动、系统、直连与 PAC，network-proxy.json，密码存凭据管理器，命令 get_network_proxy / save_network_proxy / test_network_proxy，C181）；permissions.rs 是系统权限的查询和打开，accent_color.rs 读系统强调色，fullscreen.rs 判断前台是否全屏（游戏模式），agent_notifications.rs 是全屏时 Agent 改发系统通知（agent_notify），settings_backup.rs 是设置备份文件的保存和重启岛
├── sync/                    # 跨设备同步：每台设备只写自己的远端目录、读全部再在本地逐条合并（engine.rs、merge.rs、clock.rs 的 HLC），后端是文件夹（backend_folder.rs）、WebDAV（webdav/）和局域网直连（lan/：配对、钉证书的 TLS、mDNS、剪贴板互传），端到端加密（crypto/），各类数据在 categories/（待办、设置、片段、链接、剪贴板收藏），设置里哪些 key 和字段跟着同步写在 settings_whitelist.json（settings_meta.rs 用 include_str! 编入）；数据文件见 docs/architecture/data-storage.md
├── theme_market.rs          # 设置 → 主题市场：经下载镜像读 TixXin/fuyu-plugins 的 themes.json（命令 get_theme_market）
├── rename_migration/        # 改名迁移（D17）：首次启动时把改名前的数据目录、凭据、开机自启、hook 迁移到 com.tixxin.fuyu，并静默卸载旧安装；各处旧名兼容的清单见 docs/architecture/contracts.md「改名兼容（D17）」
├── uninstall_cleanup.rs     # 卸载前清理：带卸载参数启动时 lib.rs 先走这里（maybe_run_from_args），同步移除 Agent 钩子、凭据和受管的数据文件后直接退出，不建 WebView、不占单实例锁
├── clipboard_history/       # 剪贴板历史（内置插件 clipboard）：监听（listener.rs，Mac 上 listener_macos.rs）、历史和图片落盘（store.rs、persist.rs：clipboard-history.json、clipboard-images/）、弹出窗口 clipboard 的定位和粘贴（popup.rs、popup_place.rs，Mac 上 popup_macos.rs）、空格预览窗口 clipboard-preview（preview_window.rs）、图片走自定义协议 fuyu-clip（image_protocol.rs）、片段（snippets.rs）、固定和收藏（pins.rs、favorites_sync.rs）、链接书签（links*.rs，clipboard-links.json）、隐私（privacy.rs、secrets.rs：认出像密钥、卡号的内容到时自动删，文字长度上限）、文字和图片编辑（edit.rs、edit_image.rs）、拖出（drag.rs）、快捷键（hotkey.rs、shortcut.rs，Mac 上 `*_macos.rs`）；background.rs 把监听和窗口登记成插件的后台项
├── coexist/                 # 开发版和正式版抢系统资源时谁让谁（F39.4）：state.rs 纯判断，mod.rs 轮询对方在不在（开发版探测单实例互斥量，正式版探测开发版持有的 dev-first 互斥量，放手后持有 release-yielded；正式版只在本机有开发版数据目录时才起线程）、`yielding()`、命令 get_dev_priority / set_dev_priority、状态翻转时让五处快捷键重新注册、正式版让出时停下审批监听（F39.5）；让出时提醒不弹横幅（`banner_visible`）；Mac 上是 unsupported.rs
├── file_shelf/              # 文件中转：路径列表（file-shelf.json）与命令；拖出调用 win32/ole.rs
├── screenshot/              # 截图（C41）：快捷键线程（hotkeys.rs，主键盘 RegisterHotKey、小键盘交给 win32/win_key_hook.rs），每个显示器先截图再给它一个常驻隐藏的选区窗口 screenshot-<n>（session.rs，截屏在 win32/screen_capture.rs），复制到剪贴板（output.rs、clipboard.rs）；系统调用经 capture.rs，Mac 上换成 `*_macos.rs`（ScreenCaptureKit、NSPanel、global-hotkey）
├── recording/               # 录屏（C41.11）：命令、倒计时、暂停计时和浮屿窗口排除在录像外（control.rs，状态在 state.rs，发 recording-state / recording-finished 给岛），录制线程（session.rs：WGC 帧经有界队列交给编码线程，满了丢帧计数）、帧节奏（pacing.rs，静止 3 个间隔才补重复帧，暂停扣时长）、尺寸码率和文件名（format.rs）、声音（audio.rs 接采集、按视频时间轴放；mixer.rs 混成 48 kHz 立体声）、GIF（gif.rs：每 1/15 秒挑一帧读回内存交给 gifski 线程）；声音采集在 win32/audio_capture.rs，画面采集在 win32/graphics_capture.rs，编码写 MP4 在 win32/video_writer.rs
├── pets/                    # Codex Pets（petdex）：只读列出 ~/.codex/pets 与 <app data>/pets，校验后以 data URL 返回图集
├── local_api/               # 本地接口（第 3 版内置插件 local-api，background.rs 把 HTTP 服务登记成后台 server，关掉插件就停）：127.0.0.1 HTTP（tiny_http）、鉴权与路由、转给 main 窗口的桥、local-api.json；switches.rs 让转给待办、Agent、剪贴板、消息的请求在那个插件关着时回 503；notify.rs 是 POST /v1/notify 的字段校验和按来源限频；settings.rs 是设置页的命令（令牌只由 Rust 复制）
├── plugin_kernel/           # 插件平台第 3 版的宿主：默认启动（设 FUYU_PLUGINS_V3=0 关掉），正式安装包用资源目录里的宿主；找 Node（找下载的状态和重试在 node_status.rs）、在数据目录的 plugins-v3/ 下拉起 packages/plugin-base 的宿主，用 platform::job 管住它（containment.rs）；keybindings.rs 同步第 3 版插件全局热键，plugin_windows.rs 管理实验独立窗口（plugin-window-<n>），restricted.rs 按主宿主报的名单启停给手动安装插件用的受限宿主（第二个 Supervisor，带 --permission）并提供命令 set_plugin_trusted（E88.3.3）；accounts.rs 是实验服务 accounts/v1 的 Rust 一侧（本机回环端口收 OAuth 回调、PKCE、换令牌和续期，令牌存凭据管理器，E88.3.7）；system_context.rs 是实验服务 system-context/v1 的 Rust 一侧（宿主方法 systemContext.snapshot / watch，有人订阅时才起的轮询线程，读法在 platform::{session, power, network_status}，E88.3.6）。看管宿主的通用部分在 crates/plugin-base
├── media_control/           # 媒体控制（内置插件 music）：Windows 读 SMTC 会话（events.rs、session.rs）、按键和操作（service.rs）、音频电平（audio.rs）；Mac 上换成 events_macos.rs、service_macos.rs，经 mediaremote-adapter（adapter_macos.rs）和 AppleScript；播放器识别和自定义播放器（players.rs，media-custom-players.json）、来源应用（source_app.rs）、进度时钟（timeline_clock.rs）；变化发 media-session-changed，也转给插件宿主（media.changed）；命令 get_media_state、media_play_pause、media_seek 等
├── calendar/                # 日历：CalDAV（caldav.rs）和 ICS 订阅链接，iCalendar 解析和重复日程展开（ics.rs，rrule），会议链接识别（meeting_link.rs），来源配置与凭据（sources.rs）
├── lyrics/                  # 音乐页歌词：本地 .lrc 文件夹（local.rs）、LRCLIB（lrclib.rs，用户开启才联网）、按歌名歌手时长匹配（matching.rs），在线结果缓存在 lyrics-cache/
├── system_levels/           # 音量、亮度变化提示：后台线程读默认输出的音量和静音、屏幕亮度（win32/brightness.rs 的 WMI、win32/monitor_ddc.rs 的 DDC/CI，macos/brightness.rs），变化时发 system-level-changed 事件；命令 get_system_levels / set_system_volume / set_system_brightness 给面板的音量亮度组件
├── system_widgets/          # 面板的系统组件：命令 get_system_stats（CPU 占用、内存、网速、电池；CPU 和网速是和上一次调用的差，stats.rs 是纯计算）、launch_quick_app（内置四项 files、terminal、calculator、settings，launch.rs）、quick_app_info / launch_quick_app_path（用户自己加的应用，只认存在的 .exe / .lnk 或 .app 绝对路径，apps.rs）；读数在 win32/、macos/ 的 system_stats.rs
├── device_events/           # 设备提示：后台线程列出在用的耳机和蓝牙音频输出（win32/audio_outputs.rs）、读蓝牙电量（win32/devnode.rs）和电源（win32/power.rs）、罗技接收器后面键鼠的电量（logitech/，经 hidapi 发 HID++，两个平台共用），变化时发 device-alert 事件；判断规则在 tracker.rs
├── bluetooth_access/        # Mac 上蓝牙权限（读蓝牙电量要用）：命令 get_bluetooth_battery_access / request_bluetooth_battery_access / open_bluetooth_privacy_settings，实现在 macos/bluetooth_access.rs；Windows 上返回 unsupported
├── device_use/              # 摄像头、麦克风正在被哪些程序使用（读注册表 CapabilityAccessManager\ConsentStore），打开系统隐私设置；Mac 上整个模块换成 device_use/macos.rs
├── caps_lock/               # 大写锁定提示（内置插件 caps-lock）：后台每 150ms 读 Caps Lock 和 Num Lock（platform::input），变化发 caps-lock-changed / num-lock-changed；Windows 上开着大写时经 UIA 看别的程序的密码框有没有焦点（caps-lock-password-field-changed）；命令 get_caps_lock_state / turn_off_caps_lock
├── mail/                    # 邮箱（命令名仍为 *_qq_mail）：附件（attachments.rs）、命令、每个邮箱一个后台服务（accounts.rs）及其崩溃后重启（supervisor.rs）、IMAP 会话、正文与内嵌图片解析、凭据
├── qq_notifications/        # QQ 通知监听；repair-qq-notification-registration.ps1 编入二进制，也可手动运行
├── wechat_reminders/        # 提醒服务与命令；source.rs 为托盘闪烁监听（examples 通过 #[path] 复用）
├── messages_plugin.rs       # 内置插件 messages：各消息来源的名字、从插件配置读开关（source_on），把每个来源的后台 worker 登记到插件内核
├── im_sources/              # 7 款聊天软件（Telegram、Discord、WhatsApp、TIM、飞书、钉钉、企业微信）的消息提醒：来源表（specs.rs）、快照（state.rs），Windows 读系统通知和任务栏闪烁（windows.rs），Mac 读程序坞角标（macos.rs），变化发 im-sources-changed
├── toast_notifications/     # Windows 系统通知的共用读取：单线程轮询 UserNotificationListener（poller.rs）、按通知缓存来源应用（cache.rs）、分给订阅的来源（router.rs）
├── app_notices/             # 其他应用的通知（内置插件 app-notices）：Windows 订阅 toast_notifications 里勾选的应用（windows.rs），专门来源已接管的应用让出（toast_notifications/router.rs 的 claimed_by），新通知发 app-notices-arrived 给岛；纯逻辑在 state.rs
├── translation/             # 快捷翻译：窗口、全局快捷键、凭据与翻译请求（mod.rs）
├── voice_input/             # 语音输入：快捷键、录音（capture.rs）、下载识别组件和模型并核对 SHA-256（download.rs、packs.rs）、经 crates/sherpa-runtime 离线识别（engine.rs）；Mac 上换成 `*_macos.rs`
├── timer/                   # 内置插件 timer 的全局快捷键（默认 Ctrl+Alt+K，配置在 plugins.yml），按下时打开岛的计时器页；Mac 上是 hotkey_macos.rs
├── plugin_try_window/       # 插件市场的试用窗口 plugin-try-<n>（E77.8.5）：命令 open_plugin_try_window（id、theme、title，返回窗口 label）/ close_plugin_try_window，同一时间只留一个，摆在设置窗口上方居中（placement.rs），设置窗口销毁时一起关，关掉时给设置窗口发 plugin-try-window-closed
├── settings_window/         # 设置窗口：按需创建与显示（mod.rs）
├── app_identity/            # 只在 macOS 上编译：应用菜单栏（menu.rs）、Dock 上的应用名和设置窗口标题，都跟岛的语言（set_tray_language）走；设置窗口开着时应用进 Dock（settings_window/dock_icon.rs），改名用 macos/display_name.rs 的 LaunchServices 私有接口，失败时退回包里按系统语言的名字
├── onboarding_window/       # 新手引导：按需创建的透明遮罩，铺满岛所在屏幕的工作区（mod.rs）；跟着真岛发位置、只在卡片上接住鼠标（overlay.rs）；卡片避不开岛时把遮罩提到岛上面（card_layer.rs，Mac 上是空实现 card_layer_unsupported.rs）
├── webview_gpu.rs           # Windows WebView2 图形兼容模式（D123）：建 WebView2 前读家目录 webview-gpu.json / FUYU_GPU_MODE / --software-rendering，按需拼 --use-angle=warp 并清理损坏 GPU 着色器缓存；命令 get_webview_gpu_state / set_webview_gpu_mode / clear_webview_gpu_cache_and_restart
├── webview_recovery.rs      # 窗口的 WebView2 渲染进程崩溃或无响应后自动重载（D66），以及 GPU 进程 60 秒内连崩 3 次自动切 WARP 软渲染重启、不稳定态退回原生托盘菜单（D123）：on_page_load 时给每个 WebView 挂一次，记 webview-crashes.log；Mac 上是 webview_recovery_unsupported.rs
├── webview_memory.rs        # 隐藏的翻译、剪贴板、托盘卡片与截图选区窗口把 WebView2 的 MemoryUsageTargetLevel 设成 Low、显示前改回 Normal（D48，默认开，设 FUYU_WEBVIEW_LOW_MEMORY=0 可关闭）；Mac 上是 webview_memory_unsupported.rs
├── webview_visibility.rs    # 窗口隐藏、显示时同步 WebView2 控制器的 IsVisible（D117、D124.6）：Tauri 的 hide() 不设它，隐藏窗口里的页面一直是 visible，动画帧和定时器照跑、缓存不释放；on_page_load 时给每个 WebView 挂一次（窗口子类在 win32/webview_visibility.rs），主岛 main 跳过首次同步但在托盘隐藏/恢复时跟随；窗口显示完、激活、还原、换屏改缩放、睡眠唤醒后若窗口可见而 IsVisible 还是 false 就改回并在 webview-crashes.log 记一行 webview-visibility-restored（窗口偶发整窗白屏时先查这一行）；Mac 上是 webview_visibility_unsupported.rs
├── webview_scale.rs         # 让每个 WebView2 的页面只按显示器缩放排版，不跟系统「文本大小」（D122）：WebView2 默认按显示器缩放 × 文本大小画，而窗口尺寸都按「CSS 像素 × scale_factor()」算，文本大小不是 100% 时内容会比窗口大；RasterizationScale 保持显示器缩放 × 文本大小（不等于它时 WebView2 会发糊），用 ZoomFactor = 1 ÷ 文本大小抵消，文本大小读注册表 TextScaleFactor；on_page_load 时给每个 WebView 设一次（含主岛 main），ScaleFactorChanged 时再设；接口在 win32/webview_scale.rs；Mac 上是 webview_scale_unsupported.rs
├── webview_frame_rate.rs    # Mac 上让页面跟屏幕刷新率（命令 set_webview_follow_display_rate）：岛展开时关掉 WebKit 的「靠近 60 帧」开关（macos/webview_frame_rate.rs，私有接口），收起 700ms 后再打开；Windows 上什么都不做
├── emit_diagnostics.rs      # 只在调试和测试构建编译，设 FUYU_EMIT_DIAGNOSTICS=1 才开：统计各事件发了多少次、多少次载荷没变，排查事件发得太频繁（docs/investigations/emit-frequency-audit.md）
├── settings_file.rs         # 数据目录里的 settings.json（D30.2）：BACKUP_KEYS 设置的文件镜像，格式同设置备份；命令 read_settings_file / write_settings_file
├── custom_fonts/            # 本地字体导入（C183）：字体存家目录的 fonts/（每个字体一份文件和一份 .json 说明），只收 ttf / otf / woff / woff2、核对文件头、最大 32 MB；命令 list_custom_fonts / import_custom_font / remove_custom_font / read_custom_font_file / open_custom_fonts_folder，增删后发 custom-fonts-changed
├── shortcut_capture.rs      # 设置窗口录快捷键期间（命令 set_shortcut_capture）：浮屿自己的全局快捷键被按下不执行，改发 shortcut-captured 给录制按钮；Mac 在 macos/hotkeys.rs 的分发里拦，Windows 在各模块的 WM_HOTKEY 里拦
├── home_dir.rs              # 家目录（#50，D30）：浮屿的数据目录只从这里取 fuyu_home(app.path())，不要直接调 app_data_dir()；FUYU_HOME → home.json 指针 → ~/.fuyu；home_dir/migration.rs 为升级时复制旧数据、重装钩子、复制待办 Markdown，见 docs/features/data-home.md；home_dir/frontend_log.rs 是命令 report_frontend_error，把窗口界面的错误记进 frontend-errors.log
├── fs_write.rs              # 整份替换应用数据目录里的文件：先写旁边的 .tmp 再改名；别的程序暂时占着（拒绝访问、共享冲突）时稍等重试
├── dev_lane.rs              # 开发版的独立身份（F38、F39）：调试构建默认是 `com.tixxin.fuyu.lane-1`（`FUYU_DEV_LANE` 换编号，`FUYU_DEV_SHARED_IDENTITY=1` 用回正式身份），岛的默认位置，凭据服务名（`service`），不改用户的链接和自启，「安装/修复」装的是正式版的 hook（脚本进正式数据目录，审批用正式版的端口和 token，agent_approval 的 `hook_url`）；dev_lane/seed.rs 在启动时复制一次正式版的凭据和数据（记在 dev-copy.json），dev_lane/data_copy.rs 是复制数据的清单和设置里要关掉的提醒
├── messenger_activation.rs  # 只在 Windows 上编译：把 QQ、微信等聊天软件的主窗口切到前台，窗口还没恢复时报错码 messenger.*（qq_notifications、im_sources 用）
├── notification_diagnostics.rs # 通知验收用：只在设 FUYU_VERIFY_NOTIFICATIONS=1 且用独立应用标识启动时开，每 500ms 把 QQ、微信提醒的状态写进临时目录的 Fuyu-notification-verification/<运行编号>.json
├── user_error.rs            # 用户看到的错误：错误码、文案参数和外部原话（D15），前端按界面语言显示；凭据管理器的通用错误；
│                            #   Mac 上的 unsupported()（错误码 platform.unsupported）和批量生成「暂不支持」命令的 unsupported_commands!
├── user_error_codes.json    # 全部错误码的清单：新 code 要加进来；Rust 测试核对它和代码里 UserError::new 用到的一致（code 只能写字面量），tests/unit/native-error.test.mjs 核对它和 errors.ts 的文案一致
├── platform_support.rs      # 命令 get_platform_support：当前系统和它还不支持的功能，前端据此在设置和岛上隐藏
├── platform.rs              # 两个平台都有的平台层模块（icon、input、job、network_status、ocr、power、private_memory、process、process_env、process_times、process_tree、session、system_stats、tree_watch）：Windows 上取 win32/，macOS 上取 macos/
├── macos/                   # macOS 平台层（G1，决定 M10），和 win32/ 一样是允许 unsafe 的地方：和 win32/ 同名同签名的平台模块（process、session、icon、job 等），以及 Mac 独有的实现（岛和托盘的 NSPanel、刘海、系统通知、毛玻璃、程序坞角标、辅助功能、热键、截屏、OCR 等），各功能在 Mac 上的支持情况见 docs/architecture/platforms.md
└── win32/                   # Win32 / COM 的安全封装，和 macos/ 一起是 crate 中允许 unsafe 的地方：window（窗口查询、枚举、前台切换）、
                             # message_window（隐藏消息窗口与安全的窗口过程）、named_mutex（探测、持有命名互斥量）、hotkey、win_key_hook、clipboard、shell_hook、input、
                             # com（COM / WinRT 初始化守卫）、audio、ole（文件拖出）、process / process_times / process_env /
                             # process_memory / process_tree、registry、credentials、dwm、icon、ocr、chinese、screen_capture、
                             # capture_targets、taskbar、taskbar_shell / taskbar_uia（找任务栏、设所有者；UIA 读任务栏按钮和托盘的范围）、taskbar_slot（任务栏里的透明占位窗口，自带消息循环线程）、uia_list / uia_tabs、console_host（短暂附着到别的进程的控制台：找装着它的 Windows Terminal 窗口、临时换控制台标题认标签，A21）、brightness、
                             # notification_state（前台是否有全屏程序）、webview_crash（订阅 WebView2 的 ProcessFailed，D66）、webview_memory（MemoryUsageTargetLevel，D48）、webview_visibility（窗口隐藏、显示时设 IsVisible，D117）、webview_scale（读系统文本大小、关掉 WebView2 的缩放自动检测、设 RasterizationScale 和 ZoomFactor，D122）、webview_shared_buffer（PostSharedBufferToScript 共享内存投递截图帧）、
                             # job（插件宿主进程的作业对象与挂起启动）、known_folder（下载文件夹等已知文件夹）、
                             # session（是否锁屏与键鼠空闲时间，和 macos/session.rs 同签名）、session_end（关机注销时先收到 WM_QUERYENDSESSION，插件宿主据此停下、不再重启 node）、audio_outputs（在用的音频输出及类型）、
                             # devnode（设备节点属性：容器、蓝牙电量）、power（电源与电池）、graphics_capture（D3D11 设备与 WGC 显示器采集，帧留在 GPU）、
                             # video_writer（Media Foundation Sink Writer：硬件 H.264 写 MP4，失败换软件；可带 AAC 声音）、
                             # audio_capture（WASAPI 录系统声音和麦克风，系统声音同时开一路静音播放流，防止没声音时断包）、
                             # input（键鼠状态、Caps Lock、发按键）、z_order（窗口上下层与置顶）、desktop（最小化全部窗口与撤销）、desktop_duplication（DXGI 桌面复制，透出窗口的玻璃）、wallpaper（桌面壁纸与变化）、
                             # app_activation（激活应用、查链接协议）、url_protocol（注册 fuyu:// 链接）、browser_url（读浏览器地址栏）、uia_links / uia_orca（UIA 点链接、操作 Orca）、ble_battery（BLE 设备电量）、
                             # network_status、winhttp_proxy（PAC / WPAD 求值）、dpapi、message_box、ocr_worker（识字子进程）、private_memory、sibling_island（找另一个岛的实例）、system_stats、tree_watch、webview_drop（外部拖入）
```
