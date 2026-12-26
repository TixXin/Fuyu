# 手机远控：行为清单

编号（G、M）出自 `docs/architecture/rust-rewrite/checklists/mobile-bridge.md`。测试名里 `flow` 是 `tests/flow/`（假手机、假中继），`wire` 是 `tests/wire.rs`（旧版代码生成的样本逐字节对照），其余是 `src/` 里的内联测试。

「主程序」指 `crypto/v1`、`links/v1`、`lan/v1` 的提供方。三个都有了，插件的测试用它们自带的假实现；主程序那一半的测试在 `app/system/machine/CHECKLIST.md`、`app/system/net/CHECKLIST.md`。

## 密钥和存什么

- [x] G1 身份密钥第一次启动时生成，只在主程序和系统凭据里；读不出就过 15 秒再试，坏了只报错，不删也不重做（`flow::old::keys_that_cannot_be_read_are_asked_for_again_and_never_made_anew`、`flow::screens::no_secret_is_kept_with_the_plugin`）
- [x] G2 接入码存系统凭据，去空白、最长 256 字，清空就删，设置页只显示有没有（`flow::relay::a_new_access_code_dials_again`、`it_enters_its_room_with_a_proof_and_the_access_code`）
- [x] G3 房间密钥每个房间一条凭据，房间号由密钥推出（`wire::the_room_and_its_proof_match_the_old_version`、`flow::relay::it_enters_its_room_with_a_proof_and_the_access_code`）
- [x] G4 名单最多 16 台，不含私钥（`flow::pairing::a_seventeenth_phone_is_refused_but_a_known_one_pairs_again`、`book::tests`）
- [x] G5 设置由主程序保管，里面没有密钥（`config::tests`）

## 扫码配对

- [x] G6 G9 二维码内容、点阵和旧版逐字节一致；一个地址都没有就不出码（`wire::the_pairing_code_is_the_same_text`、`wire::the_picture_of_a_code_has_the_same_dots`、`flow::pairing::the_code_holds_what_the_phone_needs_and_nothing_of_the_cards`、`no_code_is_made_when_a_phone_could_not_connect`）
- [x] G7 G8 令牌 24 字节、5 分钟、只用一次、最多 4 个；作废、重出、到时间、插件重开都失效（`pairing::tests`、`flow::pairing::a_token_works_once`、`a_token_ends_with_its_time_a_discard_or_a_new_code`）
- [x] G10 中继开着时先开一个临时房间；中继 300 毫秒没应也照样出码（`flow::relay::a_code_brings_the_phone_through_a_room_of_its_own`、`a_code_shows_even_when_the_relay_does_not_answer`）
- [x] G11 满 16 台拒新手机，已配过的同一台可以重扫（`flow::pairing::a_seventeenth_phone_is_refused_but_a_known_one_pairs_again`）
- [x] 握手走完、手机的第一条消息到了才写进名单；同编号的手机钥匙变了，要先在电脑上吊销再扫（`flow::pairing::a_code_alone_changes_nothing_on_the_list`、`a_paired_phone_is_not_replaced_by_another_key`）
- [x] 复制配对码不进剪贴板历史，码不进状态、不进页面文字（`flow::screens::the_code_is_copied_without_a_trace`）

## 不扫码配对

- [x] G12 默认关，只在直连上接受（`flow::asking::it_is_off_unless_it_was_turned_on_and_never_comes_through_a_relay`）
- [x] G13 先承诺后揭示，6 位数字两边一致（`wire::the_check_code_and_its_promises_match_the_old_version`、`flow::asking::a_nonce_that_does_not_fit_its_promise_ends_it`）
- [x] G14 两边都点了才进名单，旧提示点了不算，提示自己消失不算允许（`flow::asking::both_sides_have_to_say_yes_to_the_same_code`、`allowing_first_waits_for_the_phone`、`one_phone_asks_at_a_time_and_an_old_answer_does_not_count`、`a_banner_that_goes_by_itself_allows_nothing`）
- [x] G15 15 秒、60 秒、2 分钟三个时限，到了都算拒绝（`flow::asking::waiting_too_long_is_a_no`）
- [x] G16 G17 一次一台，每分钟 5 次、每小时 20 次，冷却 15 秒、5 分钟、15 分钟，手机主动取消不记（`flow::asking::a_no_on_the_computer_cools_the_phone_down`、`cancelling_on_the_phone_is_no_offence`、`pairing::tests`）
- [x] G18 G145 旧请求回 `upgrade-required`，电脑提示升级（`flow::asking::an_old_phone_app_is_told_to_update`）

## 认人

- [x] G19 三组 ECDH 的输入、标签、每个方向一把密钥，和旧版逐字节一致（`wire::a_greeting_of_the_phone_app_is_answered_byte_for_byte_like_the_old_version`、`frames_after_the_greeting_match_the_old_version_both_ways`）
- [x] G20 时间差超过 10 分钟拒，随机数记 20 分钟（`wire::a_greeting_from_another_time_or_with_a_changed_text_is_not_taken`、`flow::pairing::a_greeting_or_a_frame_sent_again_does_nothing`）
- [x] G21 编号和公钥都对才认（`flow::pairing::only_a_phone_on_the_list_with_its_own_key_gets_in`）
- [x] G22 重发的帧不处理（`flow::pairing::a_greeting_or_a_frame_sent_again_does_nothing`；序号和比较在主程序）
- [x] 握手走完才换下上一次的会话；没走完的有个数和时限（`flow::pairing::a_greeting_without_proof_does_not_cut_a_phone_off_and_ends_in_time`、`flow::relay::a_greeting_without_proof_leaves_the_session_on_the_relay_alone`）
- [x] G23 每收一条再核一遍名单（`flow::pairing::a_revoked_phone_is_cut_off_and_stays_out`）
- [x] G24 指纹（`flow::screens::every_page_passes_the_checks_in_both_languages`）
- [x] 插件换新、崩溃重开后手机不掉线，序号接着走，直连和中继都一样（`flow::pairing::numbers_go_on_when_the_plugin_is_opened_again`、`flow::relay::a_phone_goes_on_over_the_relay_when_the_plugin_opens_again`）

## 名单、断开、撤销

- [x] G25 吊销：删名单、断直连、换房间（`flow::pairing::a_revoked_phone_is_cut_off_and_stays_out`、`flow::relay::a_revoked_phone_costs_everyone_the_room`）；推送登记和新建会话资格新版还没有
- [x] G26 手机解除配对，回完应答才删（`flow::pairing::a_phone_that_unpairs_hears_the_answer_first`）
- [x] G27 关着时也能吊销（`flow::relay::a_phone_can_be_revoked_while_the_plugin_is_off`）
- [x] G28 M5 换房间先存密钥再切换，存不下就继续用旧的；旧房间留 30 天、最多 16 个（`rooms::tests`、`flow::relay::the_old_room_stays_when_the_new_one_cannot_be_kept`）
- [x] G29 改名带着原来的名字，手机证明自己之后才改（`book::tests`、`flow::screens::a_paired_phone_shows_how_it_is_connected`）
- [x] G31 手机走了就停订阅、放开防休眠（`flow::calls::a_phone_follows_eight_sessions_and_none_once_it_is_gone`、`flow::pairing::a_phone_keeps_the_computer_awake_only_while_it_is_there`）
- [x] G32 G34 M1 M2 旧名单读不出：占着端口回 `records-unreadable`，每 15 秒再试（`flow::old::a_list_that_cannot_be_read_turns_no_phone_away`）
- [x] G33 旧名单坏了：原文件不动，下次启动从空名单开始（`flow::old::a_damaged_list_is_left_alone_until_the_next_start`）。新版自己的名单由主程序存，坏了有上一份
- [x] 搬过一次后，新版的数据就算丢了也不再读旧名单，吊销过的手机不会回来（`flow::old::a_revoked_phone_does_not_come_back_from_the_old_list`）

## 手机点「允许」

开关在主程序的设置里，按手机一台一台勾，默认全关，有配过对的手机时才显示。放不放行由主程序判，插件只转交。

- [x] 点的那一下由主程序自己从加密帧里读出来，帧要由那台手机的长期公钥和这次现做的钥匙一起协商出的编号钥匙解开（`crypto::tests::whoever_listens_hears_only_numbered_frames_with_the_keys_a_fresh_one_was_agreed_with`、`tests::phones::only_a_frame_of_the_phone_remote_counts_as_a_tap`）
- [x] 没勾、没点、点了别的、已用过、过了 10 秒、内容变了、请求没了、丢了钥匙、插件停了、手机吊销了，都不放行（`app/system/relay/src/tests/phones.rs`）
- [x] 只认随程序带的手机远控、AI 会话和代理插件这一条链，多一环、少一环、换一个、冒名的都拒（同上 `another_chain_of_plugins_is_refused_at_every_step`、`a_plugin_that_only_has_the_name_is_refused`）
- [x] 只能允许这一次；「本会话允许」、回答提问、带改写内容的都拒（同上 `nothing_but_allowing_once_goes_through`）
- [x] 先写下是哪台手机，写不进去就不放行；电脑上弹一句谁允许了什么（同上 `what_cannot_be_written_down_is_not_allowed`、`agent-claude` 的 `who_allowed_it_from_a_phone_is_said_on_the_computer`）
- [x] 整条路跑过一遍：没勾被拒，勾了放行，插件被杀后还能用，换成内容不同的同名插件被拒，取消勾选被拒（`app/fuyu/tests/phone.rs` 的 `a_tap_on_a_phone_the_user_ticked_allows_one_request_and_every_other_is_refused`）
- 从市场或文件装的版本和随程序带的不一样时，手机点「允许」被拒，要在电脑上点
- OpenCode 的「允许」是它自己的回答格式，手机上点不了，拒绝可以
- 原文超过 60,000 字节的请求只能在电脑上允许

## 审批

- [x] G35–G38 四档（`flow::approvals::each_grant_reaches_only_so_far`）
- [x] G60 迟到、内容变了、已处理：回 `NOT_FOUND`、`ALREADY_DECIDED`（`flow::approvals::a_request_that_changed_or_went_is_not_decided`、`what_the_computer_answers_is_told_in_the_words_phones_know`）
- [x] G61 G63 G118 答法要合请求，提问解析不出就标成不能决定（`flow::approvals::an_answer_has_to_fit_its_request`）
- [x] G62 G117 范围对不上回 `SCOPE_MISMATCH`，没到最高档不给范围（`flow::approvals::an_answer_has_to_fit_its_request`、`requests_that_come_and_go_are_told_at_once`）
- [x] G64 附言 500 字，去控制字符（`flow::approvals::a_decision_goes_on_with_what_it_was_made_about`）
- [x] G65 M15 不带 `acceptEdits` 发话，一律回不支持（`flow::approvals::only_a_sent_message_counts_as_sent`）
- [x] G116 来了、关了马上告诉手机（`flow::approvals::requests_that_come_and_go_are_told_at_once`）
- [x] 断线、过了一天、插件重开都不放行，重发同一帧只算一次（`flow::approvals::leaving_waiting_and_opening_again_decide_nothing`、`a_decision_sent_again_is_made_once`）
- [x] 审批编号由主程序发，插件重开后不变，拿不到编号就不列（`flow::approvals::requests_go_by_the_numbers_the_main_program_gives`）
- [x] 配对名单一变就告诉主程序（`flow::approvals::the_main_program_is_told_which_phones_are_paired_and_when_one_is_gone`）

## 连接

- [x] G58 总开关关掉就全停（`flow::pairing::turned_off_it_leaves_nothing_behind`）
- [x] G84 M12 M13 地址怎么挑、上限几个，配对码不带网卡地址（`address::tests`、`flow::pairing::the_code_holds_what_the_phone_needs_and_nothing_of_the_cards`）
- [x] G85 G109 欢迎包带地址、房间和唤醒信息（`flow::pairing::a_phone_pairs_with_the_code_and_comes_back_without_it`）
- [x] G86–G89 端口、路径、条数、帧长、时限、探活都交给主程序（`flow::pairing::the_port_is_the_one_phones_know`、`a_link_has_to_say_who_it_is_before_anything_else`）
- [x] 没配过对、没在配对、也没让手机找得到时，一个端口都不开，也不广播；最后一台吊销后端口关上（`flow::pairing::no_port_is_open_while_no_phone_is_expected`）。旧版一打开就占着端口
- [x] 端口被占就往后试，共 10 个；页面写明实际用的是哪个，配对码、欢迎包、广播里都是实际的；手机认得哪个，下次先用哪个（`flow::pairing::a_taken_port_makes_way_for_the_next_one_which_paired_phones_then_know`）
- [ ] 旧版开着时新版先起，占了后面的端口；旧版退出后要等新版重开或改设置才换回原来的端口，这之前只存着旧地址的手机直连不上
- [x] G90 M3 端口都开不了，中继和广播也不启动，也不出码（`flow::pairing::nothing_starts_when_every_port_is_taken`、`a_code_waits_for_the_port_and_says_so_when_there_is_none`）
- [x] G91 广播默认关，内容和旧版一致；服务名加了 `-n`，和旧版同时开着也不撞，换了端口时名字后面写上端口（`wire::a_phone_on_the_same_network_reads_the_same_notice`、`flow::asking::turning_it_off_ends_a_question`）
- [x] G95 中继地址只认 `ws`、`wss`，最长 512，不带查询参数和账号（`address::tests`）。旧版的「官方托管」地址是空的，本来就用不了，不搬
- [x] G96 房间证明（`wire::the_room_and_its_proof_match_the_old_version`、`flow::relay::it_enters_its_room_with_a_proof_and_the_access_code`）
- [x] G98 G99 一条中继链路大家共用，谁走了只丢谁（`flow::relay::phones_share_one_link_and_leave_it_alone`）
- [x] G106 G107 防休眠（`flow::pairing::a_phone_keeps_the_computer_awake_only_while_it_is_there`）
- [x] G110 锁屏、解锁、保持唤醒的变化告诉手机（`flow::calls::locking_and_staying_awake_are_told`）

## 会话、发话、待办

- [x] G111 会话列表带待审批个数（`flow::calls::sessions_come_with_what_waits_in_them`、`a_change_of_the_sessions_is_told_as_counts`）
- [x] G112 对话分页，一帧放得下（`flow::calls::a_conversation_is_read_from_its_end_backwards`、`a_long_conversation_fits_into_one_frame`）
- [x] G113 M19 每台最多订 8 条，只发给订了的（`flow::calls::a_followed_session_sends_only_what_is_new`、`a_phone_follows_eight_sessions_and_none_once_it_is_gone`）
- [x] G115 斜杠命令给空列表，不报错（`flow::calls::what_a_session_can_do_is_told_with_a_reason`）
- [x] G120 G121 G144 发话长度、24 小时内同一个 `clientId` 只发一次、不带的每次都发（`flow::approvals::only_a_sent_message_counts_as_sent`）
- [x] G126 G127 发不了给原因，打断直接转（`flow::calls::what_a_session_can_do_is_told_with_a_reason`）
- [x] G138 待办四个方法（`flow::calls::todos_go_both_ways`）
- [x] G139–G141 G146 没有的方法回 `UNKNOWN_METHOD` 加一句话，`methods` 只列真有的（`flow::calls::about_names_every_method_there_is`）

## 界面和迁移

- [x] 9.1 设置页每种状态、中英文（`flow::screens::every_page_passes_the_checks_in_both_languages`）
- [x] 系统不让读密钥：报出原因，不自动反复弹框，不新建，点「再试一次」再读（`flow::old::keys_that_cannot_be_read_are_asked_for_again_and_never_made_anew`）
- [x] M9 M23 旧设置分不清的一律当关（`config::tests`）
- [x] 旧版名单、设置、房间密钥搬过来，手机不用重新配对（`flow::old::a_phone_of_the_old_app_needs_no_new_pairing`、`the_old_settings_and_rooms_come_along`、`a_locked_keychain_puts_the_move_off`）

## 等主程序

- [x] `crypto/v1`：私钥、会话密钥、帧序号都在主程序，用旧版样本对过（`app/system/machine/CHECKLIST.md`「钥匙」一节）；插件崩溃后只留在用的钥匙，主程序没有身份钥匙了就重新读（`flow::pairing::only_the_keys_in_use_outlive_a_crash`、`an_identity_the_main_program_no_longer_holds_is_read_again`）
- [x] `links/v1`：监听（G86–G90、M11、M14、M30）、拨中继（G97 1 秒翻倍到 30 秒、G98 每 25 秒一次心跳、M28）
- [x] `lan/v1`：网卡列表、mDNS 广播（G91–G93）
- [x] `agents.approvals/v1`：换成 AI 会话插件的正式契约；G41 的限频、G66「岛关着时等不等手机」在那一侧
- [x] 进随包名单，默认关，旧版开着的也要自己再开一次（`the_plugins_that_are_off_at_first_say_so`）；旧凭据登记了，第一次开时抄过来，旧的不删（`every_old_plugin_that_kept_secrets_is_carried`、`the_phone_keeps_its_old_keys_and_the_old_app_keeps_them_too`）

## 用手机 App 的客户端代码验过

`app/fuyu/tests/phone.rs`：真的主程序沙箱、密钥、监听和拨号，跑打包好的插件；对面是手机 App 用的 `packages/mobile-client` 原样的代码，中继是 `packages/mobile-relay`，全在 127.0.0.1。只有凭据库、剪贴板和旧版数据是假的。要先打包 `mobile-bridge`、`agents`、`agent-claude`，再设 `FUYU_TEST_PLUGINS` 跑 `cargo test -p app-fuyu --test phone -- --ignored`，机器上要有 Node。

- [x] 不改就能配对、调用、重连；局域网和中继都行
- [x] 插件换新、插件进程被杀，手机都不掉线，两条路都一样
- [x] 吊销后连不上，端口关上；配对码用过一次就作废；停用后端口关上
- [x] 访问码重开时读得慢、读了两遍，没变就不重拨中继（`flow::relay::reading_the_access_code_late_and_twice_does_not_cut_the_relay`）

## 要真手机验

- [ ] 手机 App 0.1 和 0.2 不改就能扫码配对、重连、重启电脑后接着连
- [ ] iOS 和安卓在同一 Wi-Fi 下能搜到电脑，两边数字一致
- [ ] 局域网、Tailscale、自建中继三条路各连一次，切 Wi-Fi 和蜂窝网能换路（G82、G83、G101–G104）
- [ ] Mac 上第一次打开：正式包弹不弹钥匙串的框，选拒绝和不理时是什么样
- [ ] 旧版升级上来的电脑，手机不重新配对就能连
- [ ] 手机连着时更新插件，真手机也不掉线
- [ ] 电脑上勾了这台手机后，手机上点允许，代理真的继续；没勾和手机断网时代理不放行
- [ ] 电脑睡眠再唤醒后手机多久连回来；网络唤醒（G109）
- [ ] 二维码在深色主题和高缩放下扫得出

## 这一版不做

手机靠 `methods` 判断有没有，没有的不显示。

- 功能面板（G42–G55、G67–G72、G134–G137）、桌面控制总开关（G56、G57、G122、G142、G143，`controlAllowed` 固定为否）
- 手机新建会话（G73–G80、G125、G30 里的资格）
- 传附件（G129–G133）、工具输出（G114）、插话 `steer`（G123）、流式更新
- 锁屏提醒和锁屏进度（`push.*`）、用量（`agents.usage`）、外观（`appearance.get`）

## 旧代码的修复提交

| 提交 | 作者 | 修的什么 | 怎么处理 |
|---|---|---|---|
| `37340b982` | tixxin | 名单读不出不能当空的（M1、M2） | 有测试 |
| `f65917399` | tixxin | 启动失败要收干净（M3） | 有测试 |
| `2e279a929` `701784421` `73b57ef09` | Tixxin | 房间读不出不新建、先存再换、扫码用临时房间（M4、M5、M7） | 有测试 |
| `85c801c34` | Tixxin | 配对房间在码出来前不能关（M6） | 有测试 |
| `8f0fe803e` `210dc18ff` `8b21d750e` | Tixxin | 手机走了不再问、取消要干净、解除配对两边同步（M8） | 有测试 |
| `7c12c0525` | Tixxin | 免扫码默认关（M9） | 有测试 |
| `4a32e68db` `ff3bb793e` | Tixxin | 没确认的连接碰不到功能、限次、握手超时（M10、M11） | 有测试 |
| `f4503d161` `d628b22d4` | Tixxin | 地址检查和上限、配对码不带网卡地址（M12、M13） | 有测试 |
| `121ea3576` `b069eb510` `678432373` | Tixxin | 畸形地址只回 400、出错也放掉端口（M14、M30） | 有测试（`app-system-net` 的 `links::tests`） |
| `0c4f3d48a` `1b4d5dfd6` | Tixxin | 换房间前把收到的处理完（M28） | 有测试（先等 200 毫秒再挂断）；断开前收尾也有（`links::tests`） |
| `f2867d017` | Tixxin | 不能靠 `acceptEdits` 绕过审批（M15） | 有测试 |
| `454e7d0cd` | Tixxin | 每台手机的订阅上限（M19） | 有测试 |
| `78f51c036` | Tixxin | 防休眠授权变了马上重试（M29） | 新版没这回事（防休眠归 `keep-awake` 插件） |
| `14fa327d0` | Tixxin | 保留改名记录 | 有测试 |
| `7e451f27f` | Tixxin | 广播开不了不影响其余 | 有测试（`lan/v1` 的失败不改状态） |
| `9d98ed89e` `75c9bc71d` `e9238750b` `1d724f039` | Tixxin | 手机端 | 新版没这回事（手机 App 不改） |
| `a38359250` `a31280430` `221598959` | Tixxin | 手机新建会话（M24、M25） | 已加条目（这一版不做） |
| `94a134ff1` `080024bc7` `3baabe296` | Tixxin | 传附件（M16–M18） | 已加条目（这一版不做） |
| `a0f221802` `ba8c716cf` `0edca8b61` `d799fee4a` `3d2f3b987` | Tixxin | 功能面板和桌面控制（M20–M22、M26） | 已加条目（这一版不做） |
| `45800164f` `906e27bf0` `1a8ac31ee` `d9ac8b6d4` `64c41d9f3` `775c00aa3` `caa5aac3a` `1e5e647db` | Tixxin | 锁屏提醒和进度（M31–M33） | 已加条目（这一版不做） |
| `f864085fd` | Tixxin | 用量 | 已加条目（这一版不做） |
| `52894aa6f` `a3f66457e` `f84a8f4c6` `4a322ec88` `3bd25deeb` | Tixxin | 手机看 Git 改动，功能已删 | 新版没这回事（插件不起子进程） |
| `7342b5095` `cab5c3d09` `084b69a36` `af4fcd3ba` `d468d117a` | Tixxin | 旧宿主、旧工具和旧测试 | 新版没这回事 |
| `5ef153c5a` `3eed2a111` `1621b7b6e` | Tixxin | 图标和二维码颜色 | 新版没这回事（二维码固定黑白，图标在 `assets/`） |

## 大小

打包后 987,166 字节，上限 1,048,576。超过 600 KB，已在 `check-rust-crates.mjs` 的 `BIG_PLUGINS` 登记。

大头是读写 JSON。为了省，读一律走 `serde_json::from_str`（`wire::read_json`），不混用 `from_slice` 和 `from_value`；映射用 `src/map.rs`，不用 `BTreeMap`、`BTreeSet`。
