# 备份和配置包：行为清单

出处：`docs/architecture/rust-rewrite/productivity.md`「11. 备份恢复」、`data-and-contracts.md`「6 备份和回退」「14 导入导出格式」「17 必须保住的规则（12–20、26）」、`features/productivity.md` 3.19。

勾上表示本插件已做到并有测试；归主程序做或缺少系统能力/契约的留空并写明缺什么。

## 一、设置备份（`fuyu-settings-<日期>-<时分>.json`）

- [x] 手动导出设置备份：`BACKUP_KEYS` 43 个键 + 内置功能开关快照（`with_switch_snapshot`），`app: "fuyu"`、`version: 1`、`exportedAt`
- [x] 保存到下载目录（或用户选的目录），重名自动加 ` (2)`、` (3)`，写出上限 2 MiB
- [x] 导出后在页面显示保存路径，提供「在文件夹中显示 / 在访达中显示」（`shell-integration/v1` `reveal`）
- [x] 导入设置备份：支持去 BOM、容忍任意大小（分块读取防超计算量），认旧应用名 `fly-island` 和旧键前缀 `focusd-island-*`（新键已有时不覆盖）
- [x] 导入校验分类提示：`notJson`（不是 JSON）、`notBackup`（不是浮屿备份）、`newerVersion`（来自更新版本）、`empty`（没有可恢复设置）
- [x] 导入预览展示将要变化的设置组、字段数与内置开关，二次确认后才发起请求
- [ ] 把导入的设置写回主程序并立即重启生效（缺 `app-settings/v1`；恢复由主程序做，插件只预览和发请求）

## 二、配置包（`*.fuyu-profile`）

- [x] 导出 `.fuyu-profile`：`format: "fuyu-profile"`、`version: 1`、递归按字母排好序、末尾换行，稳定可重现
- [x] 导出与解析均过滤本机键（`MACHINE_KEYS`、`MACHINE_FIELDS`）、内置本机键（`LOCAL_ONLY_BUILTIN_KEYS` 与 18 个本机词）、插件路径与命令（`take_local`），把略过项记入 `machineSpecific`
- [x] 递归剔除全部 13 个密钥词（`password`、`passwd`、`token`、`secret`、`authcode`、`apikey`、`credential`、`cookie`、`authorization`、`bearer`、`webhook`、`privatekey`、`accesskey`），含嵌套对象和数组
- [x] 解析 `.fuyu-profile`：限 ≤1 MiB（`tooLarge`）、去 BOM、校验 `notJson` / `notProfile` / `newerVersion`，`plugins` 和 `machineSpecific` 各最多 500 项，校验插件 id 与 semver 版本范围
- [x] 配置包预览计划（`plan_profile`）：列出要安装的插件、从文件装的插件（提示自己找包）、市场有更新大版本提示、开关变更、插件配置变更、内置功能变更、设置变更、快捷键变更
- [x] 跨系统（Windows ↔ macOS）时跳过快捷键并在预览中说明跳过个数；跳过插件数据快照（`storage`）并提示；标记未签名或带签名但未核对
- [x] 服务器地址与加密设置保护：识别 URL / 域名 / 主机 / 端口 / 合法 `%XX` 编码，识别 TLS / 证书校验 / 加密降级词（忽略无关词如 `verifyEmail`）；有密钥的插件地址变了或加密降级时默认保留本机值，勾选后才放行；无法匹配的含密钥列表保留本机并列进「重新设置」
- [ ] 把配置包直接应用到主程序（装市场插件、改开关、写其他插件配置、改快捷键）（缺 `profile/v1`、`plugins/v1`、`settings/v1`、`market/v1`、`commands/v1` 写快捷键能力）
- [ ] 双击 `.fuyu-profile`、`fuyu profile export` / `apply` 命令行、首次引导导入（归主程序 `profile` 块）

## 三、按时自动备份与本地备份管理

- [x] 定时备份计划：支持开/关、周期（每天 / 每 3 天 / 每周）、时刻（`HH:MM`）、保存目录、保留份数（3 / 5 / 10 / 20）
- [x] 使用 `timer/v1` 登记到点，支持时区变化和时钟跳变后重排（`clock` 事件），不每秒唤醒
- [x] 定时备份失败时不立即死循环重试，用 `retry_after` 指数退避并在页面与横幅提示，可手动重试
- [x] 按保留份数清理旧的定时备份，置顶（固定）和受保护的备份永不被清理
- [x] 可选通过 `archive/v1` 打包备份目录/文件为 `.zip`，显示实时进度并点名漏掉的文件
- [x] 支持删除定时备份时用 `toast` 撤销（倒计时结束才真正删盘），支持在文件夹中显示

## 四、备份和恢复

- [x] 列出主程序给全部数据做的备份（`backup/v1` `list`），写明时间、为什么做的、版本、大小和略过几个文件
- [x] 「现在备份」（`make`）和「恢复…」（`restore`）：问用户和重开都由主程序做，插件不重复问；磁盘不够、备份坏了、不在了、上一次没做完各有一句话
- [x] 旧版留下的备份另放一段，没有就不显示；新版恢复不了，写明要用旧版恢复

- [x] 读取并列出备份目录 / 旧家目录 `backups/pre-update-*` 中的快照清单（`manifest.json` version 1，`fromVersion` → `toVersion`，`toVersion == "sync"` 显示「第一次同步前」），按时间倒序
- [x] 读取 `restore-pending.json`（只依赖 `id` 字段）并提示等待重启恢复；检测比最新备份更新的 `plugins.broken-*.json`
- [x] 校验备份 `id`（防路径穿越）与条目相对路径白名单（拒绝 `..` 与未知路径）
- [x] 使用 `Pace` 分块读取并用 SHA-256 逐文件校验快照完整性，大备份单条消息不超计算量
- [x] 升级前自动整份备份、恢复、磁盘空间检查、断电续做：主程序做（`app/market` 的 `backup`）
- [ ] 回退旧版本、`newerValues` 补回：归主程序，还没做

## 五、界面与通用质量

- [x] `text/zh.toml` 与 `text/en.toml` 键完全一致，所有用户可见文案中英文双语（`assert_texts` 通过）
- [x] 窄窗口布局（tabs 分栏、短标签不溢出）、空状态、加载/进度状态、出错状态均有清晰展示与测试（`fake.audit` 中英双语全页与横幅均通过）
- [x] `.wasm` 体积在大插件的 1 MB 以内：实测 `669,385` 字节
- [x] 无 `unsafe`、无源码注释、单 `.rs` 文件不超 800 行、`scripts/check/check-rust-crates.mjs` 通过

## 六、旧代码修复提交对照

- [x] `82f642e66` 插件路径和命令留在本机、有密钥插件换服务器前先问：已实现并有测试
- [x] `6b11204e4` 内置功能启动路径、代理、本机授权不进配置包：已实现并有测试
- [x] `ad2e738dd`、`d3615f94b` 名字像密钥的字段递归剔除（含嵌套和列表）：已实现并有测试
- [x] `6ff54d0f1`、`b7e3e69bf`、`dfbf8d90c` 密钥只属原项和原地址、地址变了先问、写不进去的点名：已实现并有测试
- [x] `2cb45f2e9`、`71d260be0`、`92f8598b7` 关加密或证书校验旁有密钥先问、只认真正和加密有关的词：已实现并有测试
- [x] `e9a359c9a` 只有 `%` 后跟两位十六进制才当编码：已实现并有测试
- [ ] `7c735e27a`、`80cf62f80` 插件设置一次写完、整份被拒且含地址一个都不写：缺 `settings/v1`（主程序写配置阶段）
- [x] `63df2c803` 选中的备份不被保留份数清理挤掉：已实现并有测试（定时备份置顶不清理；主程序升级前快照 `keeps` 归主程序）
- [x] `95ed46b99` 恢复确认写明包含范围：主程序的确认框写明；旧版备份仍区分升级前与第一次同步前
- [ ] `89d3cf557` 恢复前全部备齐、空间不够一个都不换：归主程序 `update-backup`
- [x] `b56c7280e` 换上前再核对校验值：插件侧分块 SHA-256 校验已实现并有测试（替换归主程序）
- [ ] `7262e8b7a`、`b62db7fe0` 断电续传磁盘满也完成、不逐个久等、留空间写记录：归主程序 `update-backup`
- [ ] `1f21e9e8d`、`a43c3548e` 坏 `settings.json` 不做成空设置备份、纯设置备份不清非设置键：归主程序 `update-backup` 与主程序写设置阶段（设置备份解析已实现）
- [ ] `a11aafe8f`、`cf3a51d19`、`73fd969af`、`489eab711`、`453ae79e0`、`c362a3cbb`、`d11b8e534`、`3cebf7f57`、`b46080e08`、`16609de2b`、`3a79c8677` 恢复/回退失败还回原状：归主程序 `update-backup`
- [ ] `2b95f35f3`、`8d9952814` 旧版本真启动才换数据、过时回退记录作废：归主程序 `update-backup`
- [ ] `644794804`、`aea414561` 恢复到重启间不存旧设置：归主程序 `update-backup`
- [ ] `4453d228f`、`650ba15e1` 恢复备份后同步不拿旧数据盖新改动：归主程序 `update-backup` 与 `sync`
- [ ] `a18d2ec03`、`0f99438bd`、`e840c3607`、`c3be39675`、`3e644e758` 退回再升级补回新选项：新版无 `localStorage` 镜像，归主程序 `migrate`
- [ ] `811d51f59` 关键数据改名前落盘：归主程序 `fs/v1` 与 `update-backup`
