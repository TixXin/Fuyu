# machine：设备与电源

- [x] 摄像头、麦克风被谁占用：有开始、没结束才算；程序名排序去重；只在变了时发
- [x] 大写锁定、数字锁定：有人订阅才每 150 毫秒看一次；第一次只报状态，两次读之间隔了 2 秒以上记为刚唤醒
- [x] 关/开大写锁定：已经是那个状态就不动；测试只用假实现
- [ ] Windows 真机上点一次关大写；Mac 上确认系统放行
- [x] 锁屏状态可读；睡眠、唤醒、锁屏、解锁发给每个订阅者，最后一个退订就停
- [x] 防睡眠：听着就是拿着，流断了就放开；两家各拿各的，同一家可以拿几份；能选屏幕也不关；系统不答应会说明原因
- [x] 插上、拔下电源：先给现在的样子，变了才再说；睡醒后重读一次；没有电池不算用电池
- [x] Windows 防睡眠跟着进程走：强行结束拿着它的进程，系统里的那份当场没了
- [ ] Windows 真机上锁一次屏、睡一次，看四个事件各到一次
- [ ] Windows 笔记本上插拔一次电源，看 `source` 各到一次
- [ ] Mac 上编一次、跑一次：`pmset -g assertions` 里有没有「Fuyu …」，强行结束浮屿后还在不在；插拔一次电源
- [x] Mac 的实现写好了，已在 Mac 上编过并跑通测试（真机硬件项待测）

# machine：密钥

- [x] 默认只看得到自己的；读别的插件的要写明全名，读到才记流水，只记插件和密钥名
- [x] 「没有」回 `not-found`，读不出回别的错误码
- [x] 每个插件 32 条、名字 64、值 8192 个字符
- [x] Windows 一条放不下时分段；写到一半失败，旧值原样、不留碎片
- [x] 旧版的两种写法（整条、`<名字>:chunk-<序号>`）都读得出；放得下的值照旧版整条写
- [x] 卸载时删掉这个插件的全部密钥（停用不删）
- [x] 密钥值不进错误信息、流水和打印输出
- [ ] Windows 真机上存一次长密钥、读回、列出、卸载，凭据管理器里不留条目
- [x] Mac 的实现写好了，已在 Mac 上编过并跑通纯逻辑与假后端测试（未碰真钥匙串）

# machine：钥匙（crypto/v1）

- [x] 插件只拿到编号，看不到私钥和会话钥匙；别的插件拿着编号也用不了、删不掉、不能替它存（`another_plugin_cannot_use_drop_or_keep_a_key`）
- [x] 和旧版逐字节一致：用旧版代码写下的一次打招呼，读得出，回的密文、随机数、序号都一样（`a_greeting_of_the_old_code_is_read_and_answered_byte_for_byte`）
- [x] 旧版存的两种写法都认；抄到插件读不到的一格，旧的那条不动，退回旧版照常用（`keys_the_old_app_kept_are_copied_to_a_place_no_plugin_reads_and_stay_for_the_old_app`）
- [x] 存着但坏了回 `damaged`，不拿新的盖掉（`a_damaged_key_is_told_and_never_replaced`）
- [x] 发送的序号由主程序数，只增不重；收到旧序号、改过的密文、对不上的随机数都不开，也不推进序号（`numbers_only_go_up_and_an_old_frame_is_never_opened_again`）
- [x] 私钥不能经 `secrets/v1` 读走：别的插件点名读不到；自己的抄进 `crypto/v1` 之后也读不到，旧那条不删；一条里夹着私钥的也只有自己能读（`a_private_key_is_read_by_no_other_plugin_and_by_its_own_only_until_it_is_taken_over`、`a_list_with_private_keys_in_it_is_read_by_its_own_plugin_only`）
- [x] 系统弹框问用户时，只有那个插件在等；用户不允许就回 `os-permission`，不新建，下次能再读（`while_the_system_asks_only_that_plugin_waits_and_a_no_makes_no_new_key`）
- [x] 刚生成的私钥参与一次协商就作废，带序号的钥匙必须有它参与：同一次协商不会又从 0 数起，也不会再算出一把同值的钥匙另作他用（`numbered_keys_never_come_twice_from_the_same_agreement`）
- [x] 只用一次的钥匙封一段、开一段就不再能用（`a_key_used_once_opens_one_text_and_seals_one`）
- [x] 对方的公钥不在曲线上、写法不对都拒（`a_public_key_that_is_not_on_the_curve_is_refused`）
- [x] 插件崩溃、换新、闲置收起：只留它点名要留的，序号接着数；停用一把不留；卸载连存着的一起删（`when_a_run_ends_only_the_keys_it_holds_stay_and_the_numbers_go_on`、`turning_the_plugin_off_drops_the_keys_it_holds_too`、`a_key_asked_for_before_the_run_ended_is_neither_held_nor_kept_afterwards`，内核一侧 `kernel/tests/ended.rs`）
- [x] 一个插件最多 256 把，一次最多 1 MB（`there_are_limits`）
- [x] 口令经 Argon2id 变成只能包钥匙的钥匙：内存最多 64 MiB、最多 10 遍，一次只算一个，在后台线程（`a_passphrase_cannot_ask_for_more_than_the_host_gives`）
- [x] 口令代价 8 MiB–64 MiB；改过的密文或绑定、长度不对的随机数都拒；没有用户点击不给恢复密钥；停用清掉内存里的钥匙（存着的留到卸载），卸载连存着的一起清。旧版代码录的样本（`samples/old-sync.json`：包钥匙、数据文件、核对值、恢复密钥）都读得出；新版写的包钥匙和数据文件让旧版代码读过一次，读得出（`a_sample_for_the_old_app`）
- [x] 旧版写法包的数据钥匙和封的文件解得开，钥匙字节不出主程序；别的插件用不了（`what_the_old_app_wrapped_and_sealed_opens_without_the_key_leaving`）
- [x] 数据钥匙能随机生成、包起、按名字存取、给校验值；恢复密钥沿用旧版写法，导出要用户点（`a_secret_is_wrapped_kept_and_typed_back_as_the_same_key`，导出要点没有单独测试）
- [ ] 真机：64 MiB 口令解一次要多久、算完内存还没还；旧版真实数据解一次
- [ ] Windows 真机上建一把、重开浮屿读回、卸载，凭据管理器里不留条目
- [ ] Mac 上编一次、跑一次

# machine：进程

- [x] `run`：时限（默认 30 秒，最长 10 分钟）、每路输出上限（默认 1 MB，最大 4 MB，切在整字上）、非 UTF-8 按系统编码读
- [x] 不经过 shell；Windows 上裸名字 `npx` 找得到 `npx.cmd`，参数里的 `&`、`%` 还是参数，批处理收不下的参数（带换行）回参数错
- [x] 起的程序放进作业对象（Mac 进程组）：超时、没人等了、插件停用、正常跑完，子孙一起收掉
- [x] 每个插件同时最多 16 个，多了回 `busy`；起程序记流水，只记程序路径，不记参数
- [x] `which` 不找当前目录，PATH 里的相对目录不算
- [x] `list`、`info`（路径、参数、父进程、启动时间；参数里像密钥的值换成 `***`）；环境变量只能用 `info_env` 点名要，像密钥的名字不给，要了哪些记流水；Windows 没有 tty
- [x] `watch_exit`：结束只报一次，带退出码；本来就没在跑、或编号已换给别人，也报结束
- [x] `login_env`：Windows 回 `unsupported`
- [ ] Windows 真机上用装着的 npx 跑一次；中文系统上跑一个只输出本地编码的命令看字对不对
- [x] Mac 的实现写好了，已在 Mac 上编过并跑通测试（进程组与父死子退、kqueue 退出码、PATH 搜索）
