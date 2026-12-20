# 手机远控「默认关 / 默认最保守」清单（只读调研，2026-12-17，仓库 HEAD 2d9945b1f）

范围：手机桥官方插件（`plugins/v3/official/mobile-bridge/`）、桌面内核与平台（`src/desktop/tauri/`、`src/desktop/ui/`）、手机 App（`src/mobile/`）。
路径都相对仓库根。行号以当前工作树为准，可能随提交漂移。

## 0. 先读这几条（会影响每一项怎么改）

1. **手机桥是从市场装的，不是内置**。`src/desktop/ui/features/builtins.json` 与 `scripts/plugins-v3` 里没有它。装上之后什么都不开：`enabled=false`（`src/model.ts:37`），关着时不开端口、不联网（README「开销和数据来源」）。
2. **「optional 宿主服务」不是用户授权**。`package.json` 的 `fuyu.inject.optional`（agents/v1、computer-control/v1、agents.transcript/v1、agents.control/v1、approvals/v1、todos/v1、system-context/v1、system-control/v1、appearance/v1、clipboard/v1、media/v1、timers/v1、file-shelf/v1、actions/v1、mobile-grants/v1、commands/v1、messages/v1、activities、settings）只表示「没有这个服务也能启动」；`required` 只有 `secrets/v1`。真正要用户点头的是 `fuyu.permissions`（approvals:read/decide、system:read/power/audio/display、computer:read/control、agents:transcript）里的写类权限。清单里没有 `network` 字段，没声明联网域名（对比 `calculator`、`weather` 等官方插件有 `"network"`）。
3. **平台里没有通用的「官方插件默认授予」路径**。现有的免授权都是按插件 id `@fuyu/mobile-bridge` 加来源（market / dev / builtin）写死的：
   - 读会话记录：`src/desktop/ui/features/agent-status/host/transcriptGate.mjs:26`，设置页同步跳过 `src/desktop/ui/windows/settings/pluginGrantNeeds.ts:20`（`ALWAYS_ALLOWED`）。
   - 发消息和停下（agents.control 的 `sendPrompt` / `interrupt`）：`desktopControlGate.mjs:20`。
   - 剪贴板写入：`src/desktop/ui/features/clipboard/host/writeGate.mjs:37`。
   - 计时器：`src/desktop/ui/features/timer/host/index.mjs:21-27`。
   - mobile-grants 的 authorize / record / revoke：`device-events/host/mobileGrantsHost.mjs:86`。
   - 唯一的一键路径是装上后弹的「允许」弹窗（`PluginInstallGrantPrompt.tsx` → `PluginGrantPrompt.tsx` → `allowPluginNeeds`），要用户点；而且 **approvals 授权被排除在这个弹窗之外**（`pluginGrantNeeds.ts` 的 `grantableHere` 对 `kind: "approvals"` 返回 false），只能去插件详情里选档。
   - 授权写入口只认设置窗口：`authorize_grant_window`（`crates/fuyu-kernel/src/plugin_kernel/mobile_surface_grants.rs:362`、`agent_approval/grants.rs:222`、`system_control_grants.rs:314`），`main` 窗口只能收回。
4. **手机授权不是按每台手机分的**。`mobile-surface-grants.json` 按「插件 × 档位（read / write / control）」记，所有已配对手机共用（`docs/architecture/plugins/mobile-surface.md:131`；安全复审把它列为可接受的取舍 5，见 `security-review.md` 的「已知取舍」表）。审批档位也是按插件，不按手机。App 里没有「按手机」的审批档位。
5. **已有一次「默认改开」的先例**：提交 `7f60652fe`（2026-12-11，剪贴板的看历史和发到电脑改成默认开）。它的提交说明里写明了一个已知缺口，见第 3 节。

## 1. 清单（共 25 项）

「所在层」按你要求分手机桥 / 内核 / 平台 / App。「存储格式或契约」写「是」的，改了会碰存盘文件、协议字段或文档里写明的对外说法。

### 1.1 手机桥配置（`<数据目录>/config.json`，11 个字段整份落盘；见第 3 节）

| # | 项 | 层 | 现在的默认值 | 可选值 | 改成默认开意味着什么（对刚装上的普通用户） | 要动的文件 | 存储格式 / 对外契约 | 会让哪份文档或隐私说明失实 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| B1 | `enabled`（开启手机远控） | 手机桥 | `false`（`src/model.ts:37`；启动时 `if (config.enabled) void restart()`，`src/host.ts` 末行） | true / false | 装完就在本机监听 `0.0.0.0:47821`、用 mDNS 广播电脑名和公钥，同一 Wi-Fi 里任何陌生人都能发配对请求（岛上弹确认，60 秒超时）；没配过的用户也被带进这条攻击面 | `src/model.ts`、设置页 `src/settings.tsx`、`src/text.ts` | 是：`config.json`；没有 `config.json` 的人（装了没点过）更新后会被带成开启 | `README.md`「设置」表首行与「开销和数据来源」「关着时什么都不跑」；`docs/investigations/mobile/security-review.md` S-系列局域网暴露项的前提写的是「用户启用了」；`docs/architecture/plugins/mobile-surface.md` 里「开了才有」的说法 | 高：把一个默认无监听的插件变成默认开监听，暴露面与「关着什么都不跑」的承诺同时变化；复审里 `discoverable` 默认开已被列为中危骚扰面 |
| B2 | `relayMode`（官方托管中继） | 手机桥（代码已备好，被常量卡住） | `hostedAvailable() ? "hosted" : "off"`（`src/model.ts:41`）。`OFFICIAL_RELAY_URL = ""`（`packages/mobile-client/src/hostedRelay.mjs:1`），所以现在恒为 `"off"`，设置页也不显示「官方托管」按钮（`settings.tsx` 的 `hostedAvailable()` 判断） | off / custom / hosted | 填上官方地址后，新用户默认走官方中继：IP、随机房间号、设备号、帧大小和时间会经过官方服务器（内容端到端加密）。这是「改一个常量」就能打开的默认值，不需要改手机桥逻辑 | `packages/mobile-client/src/hostedRelay.mjs`（`OFFICIAL_RELAY_URL`）；手机 App 同一个常量的来源 `src/mobile/src/core/client.ts` / `selfHost.ts` | 是：官方中继地址属于对外契约；`config.json` 里已存 `relayMode:"off"` 的人不会变（见第 3 节） | `docs/releases/mobile/privacy-and-compliance.md` 第 30-31 行「情况 A / 情况 B」与第 53、57 行问卷口径（现在是情况 A：只直连 + 自建）；`src/website/privacy/index.html`；`store-listing.md` 隐私段；README「设置」表「中继：不用 / 自建中继」；`docs/architecture/plugins/mobile-push.md` | 高：改变隐私分类（App Store 隐私问卷与 Google Play 数据安全表要从情况 A 改到 B）；上线要先把官方中继部署好并过复审里的 S-01 / S-05 前置修复 |
| B3 | `pushMode` / `pushGatewayUrl`（锁屏提醒网关） | 手机桥 | `hostedAvailable() ? "hosted" : "custom"`，`pushGatewayUrl=""`（`src/model.ts:46-47`）。现在恒为 custom+空，等于不发锁屏提醒；`store.ts:44-47` 对没有 `pushMode` 字段的旧配置在官方可用时迁成 `"off"`（保护老用户） | off / custom / hosted | 填官方地址后，新用户装上就向官方推送网关登记（推送令牌、房间号哈希、IP 会被网关看到；正文密文）；手机仍要自己点开通知权限，所以实际生效要手机端 A1 也开 | 同 B2；另有 `src/pushDelivery.ts`、`src/pushNotifier.ts`（发送端，不用改） | 是：同 B2；旧配置迁移分支 `store.ts:44-47` 的行为随 `hostedAvailable()` 变化 | 同 B2；加 `docs/architecture/plugins/mobile-push.md`、`privacy-and-compliance.md` 第 14-15、61、65 行 | 高：同 B2，且涉及推送令牌这个标识符 |
| B4 | `allowDesktopControl`（允许远程控制桌面） | 手机桥 | `false`（`src/model.ts:43`）。关着时：① 带 `bringsToFront` 的会话把 `canSendPrompt` 改成 false 并回 `DESKTOP_CONTROL_NOT_GRANTED`（`src/handlers.ts:129-132`）；② 发消息不传 `allowForegroundFallback`，不能把桌面 App 拉前台代为输入（`handlers.ts:134-137`、`:282`）；③ 会话附件上传四个方法全拒（`handlers.ts:150-158`、`:169-193`） | true / false | 手机能把电脑上的 Claude 桌面版窗口拉到前台再打字；手机上选的图、文件能作为附件落进电脑磁盘（`session-attachments` 目录）并把路径拼进提示词。静默终端通道（tmux 等）本来就不看这个开关 | `src/model.ts`、`src/settings.tsx`、`src/text.ts`（`allowControlHint`）；手机 App 里只是读 `desktop.about.controlAllowed`，不用改 | 是：`config.json`；`desktop.about` 的 `controlAllowed` 字段是协议；注意 `package.json` 没声明 `computer:control` 授权要求，这个开关是插件自己的 | `README.md`「发消息」行与「设置」表；`docs/architecture/plugins/mobile-agent-protocol.md` 约 225-227 行（「要打开『允许远程控制桌面』」「手机要显式同意拉前台」）；`docs/investigations/mobile/security-review-followup.md` 第二节整张表的「关着」列；手机 App 文案 `src/mobile/src/i18n/replyReasonZh.ts:3`、`sessionZh.ts:109,120` | 高：它是「远程在你电脑上输入」的总闸，复审 N-01 已经指出手机能用 `permissionMode:"acceptEdits"` 绕审批档位，默认开会把这个口子给所有人 |
| B5 | `keepAwake`（手机连着时不让电脑休眠） | 手机桥 | `false`（`src/model.ts:44`）。打开后只在有手机会话连着时调 `system.setKeepAwake`（`src/runtime.ts:80-86`），断开后释放 | true / false | 手机一连上电脑就不睡眠，笔记本合盖外的待机被推迟，耗电。**要同时有 `system:power` 授权**，没有就静默失败（`.catch` 里回滚 `awake`），默认开不会真生效，还会让设置页显示开着 | `src/model.ts`；若要真生效还要用户授 `system:power`（见 P3） | 是：`config.json` | `README.md`「设置」表「手机连着时不让电脑休眠 关」 | 中：耗电；与内核「AI Agent 防休眠」是两套独立开关，容易叠加 |

### 1.2 内核：手机表面授权（`<fuyuHome>/mobile-surface-grants.json`，只存显式选择）

出处统一：默认表 `src/desktop/tauri/crates/fuyu-kernel/src/plugin_kernel/mobile_surface_grants.rs:12-23`（`DEFAULT_READ_SURFACES`、`DEFAULT_WRITE_SURFACES`），判定 `:113-119`（`default_allows`）和 `:172-177`（`allows`：有存值用存值，否则用默认），设置页行定义 `src/desktop/ui/windows/settings/mobileGrantRows.ts`（`PANELS`、`clipboardOwner`、`desktopOwner`），开关 UI `MobileSurfaceGrantGroup.tsx`。**现在已经默认开的**：六个内置面板（media、system、timers、file-shelf、actions、calendar）的只读，剪贴板的只读和可写。下面是**仍然关着**的：

| # | 项 | 层 | 现在的默认值 | 可选值 | 改成默认开意味着什么 | 要动的文件 | 存储格式 / 契约 | 会让哪份文档失实 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| K1 | `builtin:media` 可写（切歌、播放暂停） | 内核 | 关（`default_allows` 的 Write 只放行剪贴板） | 开 / 关 | 手机能控制电脑正在播放的音乐，不影响别的应用 | `mobile_surface_grants.rs`（`DEFAULT_WRITE_SURFACES` 加一项，并确认 `default_allows` 的 Read 分支不重复）；`mobileGrantRows.ts`（`PANELS` 里 media 的「写」行文案）；`mobile_surface_tests.rs` | 是：`mobile-surface-grants.json` 语义；`prune` 行为见第 3 节 | `docs/architecture/plugins/mobile-surface.md:127-136` 三档表；README「电脑页」行（「切歌和计时器是可写档…其余在…打开」） | 低：只动音乐播放，可随手撤 |
| K2 | `builtin:timers` 可写（新建 / 暂停 / 延长 / 删除计时器） | 内核 | 关 | 开 / 关 | 手机能改电脑上的计时器；能关掉正在响的闹铃，也能删用户的计时器 | 同 K1 | 同 K1 | 同 K1 | 低：浮屿自己的数据，无外部副作用，但能删数据 |
| K3 | `builtin:file-shelf` 可写（手机往电脑文件架放文件） | 内核 | 关 | 开 / 关 | 手机能向电脑写入文件，局域网单个最大 100 MB，中继 3 MB，落在插件数据目录 `received/`；同一台手机已配对即可 | 同 K1；`plugins/.../src/shelfTransfer.ts`（限额，不用改） | 同 K1 | 同 K1；README「文件互传」行（「放文件要文件中转的『可写』档」）；`filesZh.ts:24` 的提示文案 | 中：磁盘占用与恶意文件落地，虽然不执行 |
| K4 | `builtin:system` 控制（音量、亮度、静音、音频输出、防休眠） | 内核 | 关（`default_allows` Control 一律 false） | 开 / 关（开时设置页二次确认） | 手机能调电脑音量亮度。**还要同时有 `system:audio` / `system:display` / `system:power` 的插件授权**（P3），两道都开才放行（`mobile-surface.md:140`） | 同 K1；`mobileGrantRows.ts` 里这行的 `confirm` | 同 K1 | 同 K1；README「电脑页」行 | 中：误触音量会吓人；控制档在岛上提示、限速 10 秒 40 次 |
| K5 | `builtin:actions` 控制（在电脑上运行动作） | 内核 | 关 | 开 / 关（二次确认） | 手机能跑电脑上登记的「动作」（只列不用输入文字的；要确认的动作先在电脑上跑一次，见 README） | 同 K1 | 同 K1 | 同 K1 | 高：动作可以是任何用户配的命令，等于远程触发电脑上的自定义流程 |
| K6 | `builtin:clipboard` 控制（粘到电脑光标处） | 内核 | 关（`Control => false`） | 开 / 关（二次确认） | 手机能把文字粘进电脑当前焦点应用，等于远程输入；打码条目仍不传 | `mobile_surface_grants.rs`、`mobileGrantRows.ts`（`clipboardOwner`）、`src/clipboardSurface.ts`（`level: "control"` 的方法，约 `:200`） | 同 K1 | `mobile-surface.md:136`、`:209`（明确写了「默认关，单独打开并二次确认」，2026-12-11 用户定）；README「剪贴板」行 | 高：用户 12-11 刚把它定为默认关；是跨应用输入 |
| K7 | `builtin:desktop`（桌面视图：窗口列表、截图、点按钮、输入文字） | 内核 + 手机桥 | 整组关（不在 `DEFAULT_READ_SURFACES` 里；方法全是 control 档，`src/desktopSurface.ts:161-166`） | 开 / 关（打开时连带只读，收回时整组关） | 手机能看电脑任意窗口的截图并点击、输入。还要用户在同页授「桌面操控」（`computer` 作用域，P4），再加 macOS 的辅助功能和屏幕录制系统授权 | `mobile_surface_grants.rs`；`mobileGrantRows.ts`（`desktopOwner`） | 同 K1 | `mobile-surface.md:73`（「默认关，在电脑设置…单独打开」）；README「桌面视图」行（「默认关」）；`store-listing.md:64,95` 提到桌面视图是功能但没写默认 | 高：等于远程屏幕查看加操控；密码管理器等在 Rust 里写死拒绝，但仍是最强能力 |
| K8 | 第三方插件在手机上的面板（read / write / control） | 内核 | 全关（`default_allows` 只认 `builtin:` 前缀的名单；其它 plugin id 一律 false） | 开 / 关 | 任何装上并声明了 `fuyu.mobile` 的第三方插件会不经用户点头出现在手机上，并可读写 / 控制 | `mobile_surface_grants.rs` | 同 K1 | `mobile-surface.md:127-130`（第三方默认关）；`services-and-slots.md:44` | 高：把授权决定权交给第三方；不建议做 |
| K9 | `agentKeepAwakeOnBattery`（用电池时也保持唤醒） | 内核 | `false`（`crates/fuyu-kernel/src/background_defaults.json:18`） | true / false | 笔记本用电池时，AI 代理在跑、手机连着时也不让系统睡眠，掉电快。同步白名单里是 `local`，不跨设备（`sync/settings_whitelist.json:68-71`） | `background_defaults.json`；设置页（AI Agent → 防休眠） | 是：默认值文件；用户已存的值走设置文件，缺省才用默认 | `docs/architecture/plugins/mobile-agent-protocol.md:509`（「笔记本用电池时默认不阻止」） | 中：耗电 |
| K10 | `agentKeepAwakeDisplay`（防休眠时也不让屏幕熄灭） | 内核 | `false`（`background_defaults.json:19`） | true / false | 屏幕不熄灭，烧屏和耗电 | `background_defaults.json` | 同 K9 | `mobile-agent-protocol.md:509`（「默认允许屏幕熄灭」） | 低（但不建议）：纯副作用，没有手机侧收益 |

已经默认开、不需要动的内核项：`agentKeepAwake: true`、`agentKeepAwakeScope: "mobileConnected"`（`background_defaults.json:16-17`）。

### 1.3 平台：插件授权（需要用户在设置窗口点）

| # | 项 | 层 | 现在的默认值 | 可选值 | 改成默认开意味着什么 | 要动的文件 | 存储格式 / 契约 | 会让哪份文档失实 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| P1 | `approvals:decide` 授权（手机能否在电脑上批准 / 拒绝 AI 代理的审批） | 平台（内核存储 + 设置页） | 无授权。`decide` 回 `permission-denied`（`services-and-slots.md:19`、`:115`）；手机只能看列表。授权入口只有插件详情，且不在安装弹窗里（`pluginGrantNeeds.ts` 的 `grantableHere`）；详情里单选默认停在 `deny-only`（`PluginApprovalGrantGroup.tsx:22`） | none / `deny-only` / `allow-and-deny` / `allow-session-and-deny`（`agent_approval/grants.rs:20-26`） | 装上并配对后，手机就能批准电脑上的 Shell、写文件审批；关岛窗口时审批会等手机（`attend`）。是整条链路里权力最大的一项 | 需要平台新做「预授权」机制：`crates/fuyu-kernel/src/agent_approval/grants.rs`（`set` 只能设置窗口调）、`PluginInstallGrantPrompt.tsx` / `pluginGrantNeeds.ts`（把 approvals 纳入一键弹窗）。**手机桥自己做不到** | 是：`agent-approval-grants` 存盘与「安装与更新后默认关闭」的平台契约 | `services-and-slots.md:19`、`:115`；`mobile-agent-protocol.md:337-339`；README「审批」行（「要先在插件详情里给它『代你审批』的权限」）；`store-listing.md:94`、`:201`（「when enabled on your computer」） | 高：平台级安全边界，授权由用户点击是设计前提 |
| P2 | `allow-session-and-deny` 档（本会话都允许） | 平台 | 无授权；文档明写「已获前两档授权的插件不会自动升级」 | 同 P1 | 手机能对带 `sessionAllow` 的请求批准「本会话内同类都放行」，一次点击放宽后续审批 | 同 P1；`approvalScope.ts`（`canAllowSession` 已按档位剥离，不用改） | 同 P1 | `mobile-agent-protocol.md:337-339`；`security-review.md` 复审表 D 行（582 行）；`store-listing.md:94,201`；README「审批」行 | 高：放宽后续审批；复审明确依赖「默认档不是这一档时剥离 `sessionAllow`」 |
| P3 | `system:audio` / `system:display` / `system:power` 授权 | 平台 | 无授权。装上后会弹一次「允许」，用户点才开（`PluginInstallGrantPrompt`）；这三项可在弹窗里一键允许，approvals 不行 | 授 / 不授，可按域撤销 | B5（防休眠）、K4（音量亮度）才真正生效；两道门（手机桥授权表加系统授权）都开才放行 | 不改平台就改不了；现成路径只有「装上后的允许弹窗」，是用户点 | 是：`system_control_grants.rs` 的存盘 | `services-and-slots.md:122`（「安装与更新后默认关闭」）；README「电脑页」行 | 中：每项单独看影响小，打包授予会放大 |
| P4 | `computer` 作用域（`computer:control`，桌面操控） | 平台 | 无授权；`desktopSurface.ts` 的 `translate` 把未授权翻成 `COMPUTER_NOT_GRANTED` | 授 / 不授 | 配合 K7，手机能点按钮、输入文字；`computer:read` 只要声明即可，不需要授权 | 同 P3；还要系统层的辅助功能与屏幕录制授权 | 同 P3 | `services-and-slots.md:29`；README「桌面视图」行 | 高：同 K7 |

已经放行、不需要动的平台项：读会话记录（`agents:transcript`）、`sendPrompt` / `interrupt`（静默通道）、剪贴板写入、计时器、`mobile-grants` 的 authorize / record / revoke，都是对 `@fuyu/mobile-bridge` 按 id 写死放行。

### 1.4 手机 App（`src/mobile/`）

App 的持久化统一走钥匙串 `core/storage.ts`（`SecureStore`，`AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY`）。设置页只有这些入口：电脑管理、连接方式、通知、手机名、生物识别、水母形象、语言、快捷回复、诊断、清缓存、演示、检查更新（`app/(tabs)/settings.tsx`）。

| # | 项 | 层 | 现在的默认值 | 可选值 | 改成默认开意味着什么 | 要动的文件 | 存储格式 / 契约 | 会让哪份文档失实 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| A1 | 通知总开关 `enabled` | App | `false`（`src/push/prefs.ts:19-20`；`readPrefs` 里 `enabled: record.enabled === true`） | true / false | 首次进入就去申请系统通知权限并向网关登记令牌。**系统权限弹窗只能由用户点，App 能做的只是提前弹**；现在的节奏是看过第一条审批后才出提示条（`ui/notifications/permissionPromptState.ts:16`，`sawApproval`） | `push/prefs.ts`、`push/controller.ts`（`enable`，约 `:309`）、`ui/notifications/PermissionPrompt.tsx` | 是：键 `fuyu.push.v1`；缺字段和显式 false 无法区分（见第 3 节） | `privacy-and-compliance.md:14-15,61`；`store-listing.md` 的「无推送则不请求通知权限」类说法（演示段 `:148,186` 写明演示模式不请求通知权限） | 中：依赖 B3 的推送网关才有意义；提前弹窗有被拒后不再弹的风险 |
| A2 | 保持连接 `keepAlive`（仅安卓） | App | `false`（`push/prefs.ts:20-21`） | true / false | 安卓上启动常驻前台服务通知（`FuyuKeepAliveService`，`connectedDevice` 类型），耗电并长期占一条通知栏 | `push/prefs.ts`、`push/controller.ts`（`setKeepAlive`）、`push/keepAlive.ts` | 是：`fuyu.push.v1` | `privacy-and-compliance.md:65`（Play Console 前台服务申报写的是用户开启后才启动）；`mobile-push.md:144`（「默认关」） | 中：Play 审核口径与电量 |
| A3 | 批准前生物识别 | App | 关。`interpretBiometricSetting`：存值为空或 `"off"` 视为关，`"on"` 为开，读失败按「开」处理（`ui/approvals/biometricGate.ts:66-73`）；键 `fuyu.biometricApproval.v1`（`core/biometricAuth.ts:20`） | on / off | 每次批准前要面容 / 指纹；没有登记生物识别的手机会被挡住或要回退口令 | `biometricGate.ts`（把「空值」改成开）；`core/biometricAuth.ts` | 是：键语义。**这是现有存储里唯一天然安全的**：显式 `"off"` 会写成 `"off"`（`:139`），所以只把「空值」改成开，不会覆盖用户选的关 | `store-listing.md:124`（审核说明里「未宣传尚未接通 UI 的 Face ID 审批锁」，需复核）；`app.config.ts` 的 `NSFaceIDUsageDescription` 写的是「可以」；`docs/architecture/plugins/mobile-agent-protocol.md:396` | 中：改变每次审批的摩擦，且无硬件的设备要降级方案 |
| A4 | 在线语音识别同意 | App | 未同意（`ui/session/speechNative.ts:10,57-70`，键 `fuyu.voiceCloudConsent.v1` 只存 `true`） | 已同意 / 未同意 | 设备端不支持的语言，会把录音交给苹果或谷歌的系统服务识别 | `speechNative.ts`、`ui/session/VoiceConsentModal.tsx` | 是 | `privacy-and-compliance.md:18,62`（写的是「用户明确同意后」）；`NSSpeechRecognitionUsageDescription` | 高：这是同意本身，默认替用户点同意不合规，**不该做**（见第 2 节） |
| A5 | 连接方式 `auto`（hosted 选项被常量隐藏） | App | `DEFAULT_LINK = { mode: "auto" }`（`core/selfHost.ts:6`）；`"hosted"` 只有 `hostedAvailable()` 才被接受（`:28-31`） | auto / direct / selfHost / hosted | `auto` 下手机用电脑下发的中继地址，所以官方中继是否用取决于 B2；这里不用单独改 | `core/selfHost.ts`（只在要默认选 hosted 时） | 是：键 `fuyu.link.v1` | 同 B2 | 低（单独看）：随 B2 联动 |
| A6 | 通知权限提示的时机 | App | 看过第一条审批后才显示提示条，用户关过就不再出（`permissionPromptState.ts:16`；`promptDismissed`、`sawApproval`） | 提前 / 现状 | 首启动就提示，转化高但更打扰；被拒后不能再弹 | `permissionPromptState.ts` | 是：`fuyu.push.v1` | 无 | 低 |

已经默认开、不需要动的 App 项：`SESSION_EDITS_ENABLED = true`（`src/ui/session/sessionEdits.ts:9`，编译期常量，也是 `useSessionEdits.tsx` 的开关）；推送四类（审批、等回复、做完、出错）按电脑默认全开（`allKinds()`，`readPrefs` 用 `!== false`，`push/prefs.ts:79-95`）；演示模式只在内存里（`core/demoGuard.ts:2`），不是持久开关，不算默认项；额度提醒（`agents.usage` 触发的 `quotaAlert`，`pushNotifier.ts:256`）没有独立开关，跟推送的「出错」类走（`wantsQuota()` 看 `error` 类是否开），所以它能不能收到取决于 B3 与 A1。

## 2. 技术上做不到，或不该由插件自己决定

1. **系统权限弹窗**：通知（A1）、麦克风与语音识别、相机（扫码配对）、本地网络（iOS 的 `NSLocalNetworkUsageDescription`）、面容 ID、macOS 辅助功能与屏幕录制（K7 / P4 依赖）、Android 电池优化和前台服务通知。只能由用户在系统框里点；代码最多决定「什么时候问」。
2. **平台级宿主服务授权（P1 / P2 / P3 / P4）**：授权写入口被锁在设置窗口（`authorize_grant_window` 三处），插件和 `main` 窗口都不能授予；平台也没有通用的「官方插件默认授予」。做法只有两条：平台新增预授权机制（含存量用户迁移和审计提示），或像 transcript 一样按插件 id 再写死一个例外（每加一条都是新的信任边界）。手机桥自己的代码做不到。
3. **配对本身**：配对要用户在手机扫码或输入码，电脑上还要弹窗确认，带 6 位核对码，60 秒无回应算拒绝（`src/pairPrompt.ts`、README「安全」）。默认开 `enabled` 不等于自动配对，也不应该绕过这一步。
4. **在线语音识别同意（A4）**：必须是用户的明示同意，是合规要求，不是可调的默认。
5. **第三方插件在手机上的面板（K8）**：授权由用户给，默认开等于替用户决定别人的代码能做什么。
6. **官方托管中继 / 推送（B2、B3）**：技术上只是改一个常量，但依赖官方服务器已上线、隐私问卷改口径、复审里的 S-01 / S-05 修完，不是插件能单方面决定的。

## 3. 老用户已存的值会不会被覆盖

| 存储 | 读取方式 | 结论 | 注意点 |
|---|---|---|---|
| 手机桥 `config.json` | `readConfig` → `normalizeConfig(stored, DEFAULT_CONFIG)`（`src/store.ts:42-49`、`src/model.ts` 的 `normalizeConfig`）：逐字段「缺省才用默认」，且 `writeConfig` 每次把 11 个字段整份写盘（`host.ts` 的 `setConfig`） | 只要用户碰过任意一个设置（包括点开启），全部字段都已落盘，改默认值不影响他们。**没有 `config.json` 的人（装了没动过）更新后会直接吃到新默认**（B1 在这里最危险） | 整份落盘带来的问题：用户没主动选过 `relayMode` / `keepAwake`，但只要改过别的项，它们的旧默认也被写成「显式值」，之后想把这些人迁到新默认，无法区分「用户选的 off」与「旧默认写进去的 off」。要迁就得加 `configVersion` 字段。另有特例：缺 `pushMode` 的旧配置被迁成 `"off"` 或 `"custom"`（`store.ts:44-47`），改这块要保留 |
| `mobile-surface-grants.json` | 只存显式选择；`allows` 有存值用存值，否则 `default_allows`（`mobile_surface_grants.rs:172-177`） | 没动过的人跟新默认走；显式选择在新默认下仍有效 | **2026-12-17 落地结论（E113.19.63，用户定：已配对的老用户也变成开）**：文件多可选字段 `defaultsEpoch`，没有它的可读文件里明确存着的条目原样保留，没存的项按新默认开，不再看配对设备或文件里有没有记录；文件不存在也吃新默认；坏文件按旧默认关且不改写；旧版 `prune` 会删掉和旧默认相同的条目，「手动关过旧默认关的项」与「没动过」分不出来，这次都变成开。下面是调研当时的缺口描述：**已知缺口（提交 `7f60652fe` 说明里写明）**：`prune`（`:267-277`）会把「和当时默认相同的存值」删掉，所以「先打开再关回去」或「显式关」在旧默认为关时没落盘，改成默认开后这类用户会被翻成开。如要避免，必须在改默认的同一版里先把现存的「关」补写成墓碑记录。**不要改 `GRANTS_VERSION`**：`read_file` 遇到版本不符返回空表（`:188` 附近），会清掉全部现有授权 |
| 审批授权（`agent_approval/grants.rs`）、系统授权（`system_control_grants.rs`） | 显式记录；没有记录就是没授权 | 不存在「默认值」可改，只能在安装时写入；存量用户停在原档位（文档明写） | 预授权只能给新装的人写，不能碰存量记录 |
| 内核设置默认值 `background_defaults.json`（K9、K10） | 设置文件里有就用设置，缺省才用该文件 | 用户改过的不受影响 | 这些键同步白名单标 `local`，不跨设备 |
| App `fuyu.push.v1` | `readPrefs`：`enabled: record.enabled === true`、`keepAlive: record.keepAlive === true`（`push/prefs.ts:96-124`） | 缺字段与显式 false 无法区分，默认改开会覆盖显式关；按电脑的四类开关用 `!== false`，已是「显式 false 才算关」，改默认不会误伤 | 如要默认开，必须先加版本字段或新增一个 `*Chosen` 标记 |
| App `fuyu.biometricApproval.v1` | 空值→关，`"off"`/`"on"` 显式（`biometricGate.ts:66-73`，`:139`） | 最安全：只改「空值」的解释，用户选的关保持 | 读失败按开处理的口径不要动 |
| App `fuyu.voiceCloudConsent.v1` | 只存 `true` | 不要默认 | 无 |

## 4. 风险汇总

高风险（12 项）：B1、B2、B3、B4、K5、K6、K7、K8、P1、P2、P4、A4。
中风险（8 项）：B5、K3、K4、K9、P3、A1、A2、A3。
低风险（5 项）：K1、K2、K10、A5、A6。

（以上合计 25 项：B1-B5、K1-K10、P1-P4、A1-A6。）

## 5. 现成路径与调研结论的补充

- 如果产品想让「新装用户少走几步」又不动安全边界，现成的、不碰存量的路径有：K1 / K2 这类只动浮屿自己数据的内置可写档（照 `7f60652fe` 剪贴板做法，改 `default_allows` 加测试）；A3 把「空值」改成开；A6 调整提示时机；`PluginInstallGrantPrompt` 里已有的一键允许（对 system 类授权）。
- 剪贴板文档里写的「自动放进手机剪贴板默认关」（`mobile-surface.md:147`）在 `src/mobile` 里没找到对应实现（只有按钮触发的 `Clipboard.setStringAsync`），可能是文档先行的功能，列清单时没算项。
- 所有「默认开」改动都要同一提交带文档与测试；`mobile-surface.md`、README「设置」表、`store-listing.md`、`privacy-and-compliance.md`、官网隐私页（`src/website/privacy/index.html` 只含 E2E 与官方模式元数据的概述，没写任何开关的默认值，所以 B2 / B3 之外基本不受影响）。
