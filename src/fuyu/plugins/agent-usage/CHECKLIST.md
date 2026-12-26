# AI 额度：行为清单

出处 `docs/architecture/rust-rewrite/agents-and-messages.md`「用量、额度与花费」。勾上表示有用假服务写的测试；没在真机的岛上看过任何一条，没查过任何真账号。

## 必须保住的规则

- [x] 不刷新、不改写别家的登录（规则 1；唯一例外 Sub2API refresh token 遇 401 换新并写回浮屿凭据：`sub2api_refreshes_on_401_writes_new_tokens_and_retries_auth_me`）
- [x] 只装 Claude 桌面应用时用它自带的 Claude Code 查（规则 2）
- [x] 问 Claude Code 时关掉它的钩子（规则 3）
- [x] 不读钥匙串（规则 4；所以 Mac 上直接查询只认凭据文件）
- [x] 没有代理时直接查询停下并说明（规则 5）
- [x] 插件里填的代理同时给插件自己问 Anthropic、Google 的请求（问 Anthropic 一定经它）；GLM、Kimi 直连；带登录的请求都不跟跳转
- [x] 没登录和连不上分开说；重新登录后马上重查（规则 6）
- [x] 正在查的时候不发第二次（规则 7）
- [x] 手动刷新跳过长退避，仍守 1 分钟下限（规则 8）
- [x] 手动刷新太快时告诉用户还剩几秒（规则 8；`tests/usage.rs` 的 `refreshing_again_within_a_minute_says_how_long_to_wait`）
- [x] 旧数字写明多旧和来源，快照后已重置的窗口不再显示旧百分比（规则 10）
- [x] 换账号、退出登录后不再显示上一个账号的数字（规则 11）
- [x] 关掉的代理不读、不占收起条（规则 14）
- [x] Antigravity 用光的窗口显示 100%，停用的额度桶不算（规则 15）
- [x] 过时的 daemon 文件跳过（规则 16）
- [x] 和旧版不同：不从语言服务的命令行参数取 `--csrf_token`。主程序不把命令行里的令牌给插件（`process/v1` 盖成 `***`，总管定不开口子）。开着 Antigravity 照常读得到（它自己写的 daemon 文件里有端口和令牌）；只有很老、不写这个文件的版本读不到本机服务，走 `agy` 的登录和 `agy usage`
- [x] 发令牌前核对听着 `127.0.0.1:<端口>` 的只有 daemon 文件写的那个进程；只连本机、不跟跳转；进程不在或端口对不上就跳过
- [x] Gemini 和 Claude / GPT 两组分开标名，各组先 7 天后 5 小时（规则 17）
- [x] Mac 读系统代理，查不到时写原因（规则 19）
- [x] 全部关掉时页面说明到哪里打开（规则 23）
- [x] 换 Key 或删 Key 马上生效（规则 11）；没有 Key 时 5 分钟才再看一次，只列名字、不读值（规则 12）

规则 9（放弃的查询不让下一次白等）新版没这回事：查询的时间只在结果回来时记。规则 22（深浅色下看得清）用主题色。

## 行为

- [x] 快照够新时不问任何人
- [x] 本地数字旧了才补查，先 `claude` 后接口，失败翻倍到 2 小时
- [x] 定时直查默认关，间隔 5 到 120 分钟
- [x] Magpie 网关在时只问它，且只认本机地址
- [x] `~/.claude.json` 的缓存只认当前账号的
- [x] Codex 会话记录；官方查询默认关；超过 10 天的窗口算月
- [x] Codex 额度地址只认 `https` 和本机地址（当前 profile 里的优先）；填了别的地址一个请求都不发、不退回官方地址，页上写「地址不是 https，没有查」
- [x] 免费重置卡显示张数、到期提醒、点开官网用量页
- [x] Antigravity：语言服务、云端、`agy usage`，周额度缺时在后台补；登录过期时问 `agy` 的间隔 15 分钟起
- [x] 到阈值提醒一次，降到阈值减 30 以下再提醒一次，第一次看就超过的只记下
- [x] 开着额度页或收起条上有额度时每 30 秒看一次；没人看时每 5 分钟看一次，所以提醒最多晚 5 分钟（旧版一直是 30 秒）
- [x] 用到 70% 变黄、90% 变红，显示剩余时颜色仍按已用
- [x] 收起条关、快用完时、一直显示三档
- [x] GLM 和 Kimi 套餐：页上填的 Key 由主程序填进请求、只发给它自己的域名；没填时用 Claude Code 配置或进程环境变量里的，按地址分平台；Key 不对时清掉数字，限流和断网保留（`glm_and_kimi_read_keys_from_process_env_when_settings_has_none`、`process_env_secrets_never_leak_to_page_state_or_wrong_hosts`）
- [x] 只写在进程环境变量里的 `ANTHROPIC_*`（Magpie 经 Windows `cmd /d /c set` 或 Mac `login_env` 读取：`magpie_reads_anthropic_variables_from_process_env`）
- [x] Claude 没登录或登录过期时能复制登录命令 `claude auth login`（`tests/usage.rs` 的 `a_signed_out_claude_offers_the_sign_in_command_to_copy`）
- [x] OpenRouter、New API、Sub2API 余额：钱包余额截断到 2 位小数不四舍五入（规则 13）、无 Key 记 5 分钟不翻凭据（规则 12）、换删 Key 立刻生效（规则 11）、Sub2API 401 自动换新（`wallet_amounts_are_truncated_to_two_decimals_without_rounding_up`、`openrouter_reads_credits_and_falls_back_to_key_limit_truncated`、`newapi_subtracts_cents_usage_and_updates_when_key_changes`、`sub2api_refreshes_on_401_writes_new_tokens_and_retries_auth_me`、`sub2api_falls_back_to_v1_usage_without_refresh_token`、`missing_relay_key_is_remembered_for_five_minutes_without_rechecking_secrets`）
- [x] DSH 余额：换到第三方模型后仍显示官方余额，自定义网关绝不去查（规则 18），余额截断到 2 位小数（规则 13：`dsh_parsers_and_custom_endpoint_guard_work`、`dsh_shows_official_balance_even_on_third_party_model_and_blocks_custom_gateway`、`dsh_and_cursor_credentials_never_leak_to_page_state_or_other_hosts`）
- [x] Cursor（明文与 `scoped:v1:` 令牌）：只读 `state.vscdb`、查 `api2.cursor.sh`、未安装隐藏（`cursor_parsers_and_token_classification_work`、`cursor_reads_sqlite_plain_token_shows_usage_and_enforces_manual_wait`、`cursor_encrypted_safe_storage_explains_sandbox_limit_and_missing_db_stays_hidden`）
- [x] WorkBuddy 已用积分与套餐快照：本地 `.jsonl` 去重与分段读（含 >4 MB 文件）、`account-snapshot.json` 套餐识别（`workbuddy_aggregates_local_credits_plan_and_handles_large_files`）
- [x] 窗口重置订阅（铃铛）：页头菜单订阅、跨重启保留、重置后 15 秒提醒、区分已确认与预计、超过 24 小时作废（`window_reset_bell_subscribes_persists_and_alerts_confirmed_or_estimated`）
- [x] 官网重置订阅：多来源去重、首次基线静默、7 天新鲜窗、60/30 分钟预告、72/24/1 小时到期、疑似前缀、只开安全 `https://` 链接、失败退避与手动 60 秒下限（`official_reset_feed_dedups_silences_baseline_and_fires_preview_and_expiry_once`、`official_reset_feed_only_opens_safe_https_urls_and_handles_backoff`）
- [x] 旧版填过的 GLM、Kimi 和 OpenRouter、New API、Sub2API 的登录搬过来一次，合在一起存的先拆开，搬到的账户打开开关（`tests/plans.rs`、`tests/relays.rs` 的 `an_old_relay_login_is_taken_apart_before_anything_is_sent`、`old_keys_are_asked_for_only_once`）
- [x] 中转密钥跟着填它时的地址走

## 还没做

- [ ] 浮屿状态栏快照这一个本地来源（接管状态栏归代理插件）
- [ ] Mac 钥匙串里的 Claude 登录（`askAnthropic`），等能不弹框地读别家条目；现在装了 `claude` 命令行就改由它查，没装时页面说明
- [ ] 桌面小组件（缺：新版主程序还没有放到桌面上的组件位置）
- [ ] 桌面小组件
- [ ] 浮屿的全局网络代理设置：主程序还没接到网络层，现在只看插件里填的、`HTTPS_PROXY` 和系统代理
- [ ] Cursor 经系统 Safe Storage 加密的登录（Windows DPAPI / macOS 钥匙串 `Cursor Safe Storage`），插件沙箱无对应能力，已识别并提示
- [ ] WorkBuddy 国内版可用积分（`wbipc` 命名管道 / Unix socket，规则 24 到 26）：插件沙箱无带对端用户校验的管道 / 套接字能力
- [ ] 花费、预算、Token 历史（`agent-cost`，规则 20、21）

## 旧版的修复提交

| 提交 | 修的什么 | 怎么处理 |
|---|---|---|
| `944e6e4ab` | Antigravity 分组、周额度由 `agy` 补、只装桌面应用时说明为什么停 | 有测试 |
| `c6d2ce66c` | 读 `antigravity-cli` 的登录，过期时让 `agy` 续 | 有测试 |
| `4fccaa949` | 别的来源都不新时用 Claude 桌面应用的记录 | 有测试 |
| `353b4f753` | 只有桌面应用时让 Claude Code 自己查；读 `~/.claude.json` 缓存 | 有测试 |
| `dd21e69fb` | 没登录和连不上分开，登录后马上恢复，找到搬走的桌面数据目录 | 有测试 |
| `0404590e6` | 正在查时不重发，手动刷新跳过退避 | 有测试（含剩余秒数 `refreshing_again_within_a_minute_says_how_long_to_wait`） |
| `5f59e472f` | Mac 系统代理，写明补查为什么失败 | 有测试 |
| `26fac14b5` | 旧数字一行写清，丢掉已重置的窗口 | 有测试 |
| `f982c4b00` | 登录换了或删了就丢缓存 | 有测试 |
| `f864085fd` | 月和天的窗口归类、Antigravity 两组标名、手动刷新真的去查 | 有测试 |
| `66e8a67c4` | 没填 Key 时别反复翻凭据 | 有测试（只列名字，不读值） |
| `4811117a0` `6da27e544` | 放弃的查询撤回记下的时间 | 新版没这回事 |
| `011325393` | 全部关掉后要能重新打开 | 有测试 |
| `78bca6698` | 受限插件不能强制刷新 | 新版没这回事（插件不分级；刷新有 1 分钟下限） |
| `c60ea618e` | 找外部程序的方式收紧 | 新版没这回事（找程序归 `process/v1`） |
| `7b7761eff` | 状态栏还给原来的文件夹 | 新版没这回事（这里不接管状态栏） |
| `6726d1df3` | 钱包余额截到两位 | 有测试（`wallet_amounts_are_truncated_to_two_decimals_without_rounding_up`、`dsh_shows_official_balance_even_on_third_party_model_and_blocks_custom_gateway`） |
| `7e3713420` | WorkBuddy 积分只算积分包 | 未做（依赖 `wbipc` 可用积分，插件无管道/对端校验能力） |
| `1b6c50048` `ecd8976d8` | 花费：超长行、归档会话 | 已加条目 |
| `36ecfa774` `bf9264955` `03de9eb1c` | Token 历史的热力图和扫描 | 已加条目 |
