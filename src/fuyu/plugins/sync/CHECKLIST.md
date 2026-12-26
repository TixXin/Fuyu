# 跨设备同步：行为清单

出处：`docs/architecture/rust-rewrite/productivity.md`「10. 跨设备同步」与「0. 几项共用的规则」，`docs/architecture/rust-rewrite/data-and-contracts.md`「5 应用数据目录和别处」「7 同步」「10 凭据」「17 必须保住的规则」第 1、2、7、20–24、62 条，方案见 `docs/architecture/rust-rewrite/features/productivity.md` 3.18、4.4、5.1。勾上表示本插件已实现并有自动化测试；因 `sdk/` 或主程序能力尚未就绪而未接通的条目保持不勾并写明原因。

## 行为

- [ ] 启动后先等 2 秒；本机改动后 5 秒推送，每 5 分钟拉取一次，电脑唤醒后自动拉取
- [ ] 同步文件夹传输：每台设备只写 `fuyu-sync/devices/<设备 id>/`，原子写临时文件 `.fuyu-tmp` 后改名替换，自动忽略网盘冲突文件与临时文件（`.tmp`、`~$`、`conflict` / `冲突`、` (2)`），识别 iCloud 未下载占位文件
- [ ] WebDAV 传输：公网强制 `https://`（本机与局域网允许 `http://`），拒绝地址内嵌账号密码，拒绝直接写坚果云 `/dav/` 根目录；支持 `PROPFIND` / `MKCOL` / `GET` / `PUT` / `DELETE`、同源重定向、Nextcloud `X-NC-Paginate` 分页、`meta.json` 的 ETag `If-Match`（兼容带引号与无引号）、600 次 / 30 分钟请求预算与 `429` / `503` / `Retry-After` 退避
- [ ] 局域网直连（端口 47321、mDNS `_fuyu._tcp`、双向 TLS 1.3、6 位配对码 2 分钟有效错 5 次作废）与局域网剪贴板互传（缺系统能力：`sdk/system/net` 目前仅有 HTTP `net/v1` 和本机 `http-server/v1`，尚无 `net.listen` / `net.tls` 双向证书监听与 `net.discover` / `net.announce` mDNS 能力）
- [ ] 断网、对方不在或网盘未挂载时本机照常使用，当轮跳过并在界面按当前语言显示原因，下一轮自动恢复
- [ ] 同步文件夹不在时按界面语言说明（中文 / 英文切换即时匹配）
- [x] 混合逻辑时钟（15 位毫秒 + 6 位计数 + 设备 id）：冲突按条目比时间，后改的赢；时间相同时保留字段更多的那份；远端超前本机 24 小时以上的时钟不拨快本机时钟
- [x] 删除必须有删除记号（tombstone），本机少了一条但无删除记号会从远端补回；删除记录保留 90 天后自动清理
- [x] 同一天的每日笔记两台电脑同时修改时两份都留，中间加 `——— <设备> ———`；一方为空或一方已包含另一方时不重复留
- [x] 大量删除刹车：单类一次合并要删至少 5 条且超过本机该类一半时暂停写入，等用户确认继续或停止同步
- [x] 远端已同步过但 `meta.json` 消失或设备数据被清空时暂停确认（`RemoteCleared`），确认前不覆盖
- [x] 远端加密头丢失、曾加密的位置变成明文、或明文位置出现加密文件时立即停下询问（`EncryptionRemoved`），确认前不读不写
- [x] 远端 `meta.json` 的 `schemaVersion` 大于 1 时整轮停下提示升级；单个类别文件 `schemaVersion` 大于 1 时仅跳过该类别并提示升级
- [x] 端到端加密格式与旧版一致：Argon2id（64 MiB、3 轮、1 并行）派生密钥封装 32 字节随机数据密钥（AAD 为 `fuyu-sync/meta.json:wrap:v1`），类别文件用 XChaCha20-Poly1305 加密（AAD 为 `fuyu-sync:v1:<schemaVersion>:<path>`）。加解密在主程序 `crypto/v1`，插件只拿钥匙编号；超过一条消息的文件分块送取。旧版代码录下的样本解得开、新版写的旧版代码读得出（主程序 `what_the_old_app_wrapped_and_sealed_opens_without_the_key_leaving`、`a_sample_for_the_old_app`）。头部口令代价超过 64 MiB 的不接受（旧版只写 64 MiB）
- [ ] 加密口令至少 10 个字符；修改口令只重包 `meta.json` 数据密钥，不重写全部设备文件；关闭加密把远端迁回明文并清理 `plugin-secrets` 远端文件；支持用本机数据重置远端（可选明文或新口令）
- [x] 恢复密钥以 `FUYU-` 开头（8 组 7 位自定义 Base32，含 3 字节校验，容忍大小写、空格与连字符，拒绝错字）；复制时写 `unrecorded: true` 不进剪贴板历史，60 秒后若剪贴板仍是该恢复密钥则自动清掉；支持导出为下载目录下的 `fuyu-sync-recovery-key-*.txt`（重名自动加 ` (2)`）
- [ ] 数据密钥存在主程序 `crypto/v1`（名字 `encryption-data-key`，插件拿不到字节），WebDAV 应用密码走 `secrets/v1`；口令与两者都不写入插件持久化状态、配置或日志，报错信息自动脱敏密码
- [ ] 大份数据与多设备文件分批处理：合并、加密迁移与远端读写接入 `fuyu_system_base::timer::Pace` 按字节预算分轮让出，单条消息不超沙箱计算量；Argon2id 在主程序后台线程跑，一次只算一个
- [ ] 同步设置（`sync-config.json`）、配对名单（`sync-lan-peers.json`）暂时读不出时：当轮停下并说明，按退避间隔重试，期间禁止覆盖原配置或清空配对名单
- [ ] 同步设置、配对名单损坏时：停下提示用户重新设置或重新配对，直到用户重新保存时才将坏文件改名 `.bad-<毫秒>` 留底
- [ ] 某一类的上次合并底稿（`sync-state/<类别>.json`）暂时读不出时：只有这一类本轮不合并也不推送，其余类别照常；底稿损坏时改名 `.bad-<毫秒>` 留底并保留本机仅首次同步项
- [x] `sync-device.json` 损坏时改名 `.damaged-<毫秒>.json` 并生成新 16 位十六进制设备 id；暂时读不出时报错而不换设备 id
- [ ] 和旧版共用位置只按旧格式写 `todos`（含每日笔记）、`snippets`、`links` 三类；新版其余类别文件名加 `v4-` 前缀隔离，避免覆盖旧版客户端
- [ ] 待办和每日笔记经 `sync.data/v1` 由待办、笔记插件读写，跨设备合并并写回（`src/planner.rs`，有测试；还没在真主程序里跑过）。归档掉的待办按删除报；待办不知道改动时间（`atMs = 0`），由 sync 和底稿比
- [ ] 短语和网址收藏经 `sync.data/v1` 与短语插件读写（`src/feed.rs`，有测试；还没在真主程序里跑过）。本轮不接：剪贴板收藏、动作、倒数日、预设、主程序设置、已装插件名单、插件设置和密钥
- [ ] 第一次同步合并前请求主程序创建升级前快照备份（缺主程序接口：`market` / `backup` 的快照创建服务尚未在 `sdk/` 暴露）
- [x] 第一次启动经 `legacy/v1` 与 `fs/v1` 只读导入旧版 `sync-config.json`、`sync-device.json`、`sync-encrypted.json`、`sync-state/`、`sync-lan-peers.json`，不修改旧文件；旧文件暂时读不出时下次启动再试
- [ ] 旧版系统凭据库中的 WebDAV 密码和同步数据密钥不会自动迁过来：主程序 `app/migrate/src/legacy.rs` 的 `ADOPTABLE` 没登记 `@fuyu/sync`。现在要重输 WebDAV 密码、用口令或恢复密钥解锁
- [x] 中英双语文案键完全一致（`assert_texts` 校验）
- [ ] 设置页与岛上同步页覆盖中英双语、窄窗口自适应（`< 420px` 不溢出）、空状态、加载/同步中状态、出错状态、确认横幅与解锁面板
- [ ] 岛关掉时后台照常定时同步（由 `timer/v1` 驱动，不依赖页面可见）

## 不带过去的旧行为（按 `features/productivity.md` 5.1）

- 给 0.4.1 以前版本补字段的 `sync/older_versions.rs`（只管旧版 `settings.json` 和外观预设，这两样新版用 `v4-` 文件隔离，不与旧版混写）。
- 455 行写死的 `settings_whitelist.json`（新版每个设置项在各自插件清单里声明是否同步）。

## 旧版修复提交核对

- [ ] `9e90359c8` 上次合并的底稿读不出不能当成第一次同步：该类当轮不合也不推；坏了改名留底并按恢复备份后的规则合（留本机 `firstMergeOnly` 项）
- [ ] `4fb1e70e6` 设置改动时间（`settings-sync-meta.json`）读不出时不存空时间、该轮不同步设置（新版设置不再走全局 `settings-sync-meta.json`；本机底稿读不出统一由 `9e90359c8` 拦截）
- [ ] `0905aae6a` 配对名单读不出不能当成「没配过」，损坏时停下并在新配对前才改名 `.bad-<毫秒>`
- [ ] `aac6eb753` 同步设置暂时读不出不能当成「没开同步」，后台接着重试，期间拒绝用空配置覆盖原文件
- [ ] `221c7149f` 插件密钥索引丢失或损坏时，只要 `secrets/v1` 凭据库里还在就不产生删除记号，不在别的电脑上误删密钥
- [x] `e3d28d85c` 旧版 0.4.1 前截图历史 7 天回退修补与减少已同意明文路径下对旧密文文件的重复询问（前半属不带过去的 `older_versions.rs`：新版没这回事；后半 `plain_agreed` 已纳入加密降级状态机）
- [x] `612ba4243` 旧版 0.4.1 前不留截图历史与第 7 个起预设补回（新版没这回事：新版设置与预设走 `v4-` 隔离文件，不与 0.4.0 混写）
- [ ] `5de781995` 同意继续明文同步后若远端再次出现新加密文件，写入前立即停下询问
- [ ] `ebd6a7895` 恢复成默认值的设置升级后不被旧版撤销（`restamp_edits` 保留 `key:` 重置规则；旧版 `older_versions` 部分新版没这回事）
- [ ] `d7e98bafb` 选择继续不加密同步时，若 `sync-encrypted.json` 里还有其他加密位置在用同一把密钥，保留本机数据密钥不删
- [ ] `650ba15e1` 恢复备份或底稿重建后，本机 `firstMergeOnly` 开关留本机的，其他电脑更新的改动照常赢
- [ ] `69a44d5ba` 明文同步位置里出现加密文件时在写入前刹停询问
- [ ] `b0e7dfc62` 同一条目的两个不同版本绝不分配相同的时间戳（`restamp_edits` 用 `known.just_after(device)` 递增）
- [ ] `4453d228f` 恢复备份后别的电脑上更新的改动仍然赢，不被旧备份覆盖
- [ ] `04994a571` 任何曾见过加密的位置变成未加密时都先问再写
- [x] `808c66be0` 没开窗口时被同步重置的设置下次开窗口不写回旧值（新版没这回事：新版无 WebView `localStorage` 双写镜像）
- [ ] `c146ff84d` 上次同步之后的本机改动无论两边时钟快慢一定生效（`restamp_edits`）
- [ ] `1dfebc175` `sync-encrypted.json` 损坏时另存 `.damaged-<毫秒>.json` 并逐行抢救可读记录，标记未知加密位置先问用户
- [ ] `82531f101` 换路径写法、大小写、URL 百分号编码或重连同一位置时仍识别为曾加密位置并询问
- [ ] `d2ab8f3bc` 恢复成默认值也作为改动同步到其他电脑
- [ ] `fb82f8ea8` 别的电脑时钟快了几天时，本机后来的编辑照样赢；超前超过 24 小时的远端时间戳不拨快本机时钟
- [ ] `0b86b16b2` 外观预设不限个数，同步与合并绝不截断为 6 个
- [ ] `9a27bf0d8` 曾加密的文件夹清空或丢失加密头后重连，上传明文前再次询问
- [ ] `324005696` 暂停询问时向用户说清为什么怀疑远端不再加密
- [ ] `7ee72d8d2` `meta.json` 丢失在曾加密位置上只问一次「加密信息对不上」，不再连问「远端被清空」；用户同意明文后记住选择
- [ ] `3c8dfafc1` 远端丢失加密头时不自动跟随降级为明文，必须用户确认
- [ ] `4b514f50c` 找不到同步文件夹的错误提示使用当前界面语言（中/英）
- [ ] `5d9053fb6` 同步停着时也从 `secrets/v1` 刷新并正确显示是否已保存 WebDAV 密码与加密密钥
- [x] 界面状态不存进插件保存数据：插件重启后从配置、密钥库和 `sync-state/state.json` 读回（含上次同步时间），设备列表和各分类的时间在下一轮同步后出现。没读到之前写「正在读取」，读不到时写原因并给「立即同步」（测试 `the_last_sync_time_comes_back_from_the_state_file_after_a_restart`、`until_the_first_round_the_device_list_says_it_is_being_read`、`a_round_that_cannot_read_the_folder_says_why_and_offers_to_sync_now`）
- [x] `764fdf2b0`、`c10518d1e` 已废弃的第 2 版插件键不再同步（新版没这回事：无第 2 版键）
- [x] `c077faa7e` `settings.json` 缺失或读不出时不误删动作等数据（新版没这回事：不再从 `settings.json` 镜像反推删除动作）
- [x] `7a0b434b4`、`dad45aa38`、`8e64f2f90`、`3b706dc5b`、`0685936ab`、`e8a976d42`、`de961a198` 旧版 `settings_whitelist.json` 字段增补与前端尺寸编辑防抖（新版没这回事：各插件自行管理设置清单与状态）
- [x] `421d498de` `clipFavorites` 无 `dead_code` 与 `type_complexity` 警告（新版全程通过 `clippy --all-targets -- -D warnings`）
- [ ] `811d51f59`、`42ca2a38b`、`f7e919b01`、`43c1348b5` 原子写临时文件再改名、坏文件留底、暂时读不出不覆盖

## Wasm 体积与真机

- [x] 随安装包带上，装好时是关着的，用户自己打开（清单里 `off_at_first`，`app/packaging/bundled.json`）

- [ ] `fuyu plugin build` 打出的 `plugin.wasm` 不超过 600 KB（614,400 字节）
- [ ] 真机：两台电脑通过网盘文件夹与坚果云 WebDAV 互通待办、每日笔记并验证端到端加密解锁
