# 快捷翻译：行为清单

出处 `docs/architecture/rust-rewrite/capture-ai-media.md`「六、翻译」。勾上表示新版做到并有测试（测试用假服务，没在真机上看过）。

## 翻译页

- [x] 14 种语言，方向 `auto` 或 `源-目标`；换源、换目标、互换的规矩用 `translator/v1` 那份，非法值回 `auto`，重启后记得
- [x] 自动判方向整个交给 `translator/v1`，这里只传 `auto`
- [x] 一次最多 5000 字；空文、超长各有提示，都不发送
- [x] 停稳后自动翻译（默认关）：停手约半秒；空的、超长的、和上次一样的、没配密钥的不发；换语言、换服务后重新来
- [x] 新的一次取消上一次；换语言、换服务、清空时在途的作废，晚到的不覆盖
- [x] 打开时原文是空的就填剪贴板（可关），剪贴板是图先识字；识字期间打了字就不覆盖
- [x] 开着自动翻译时，自动填进来的内容像密钥就不自己发出去（旧版没有这一条）
- [x] 标了私密的不自动填，手动粘贴照填；手动粘贴没有字时说明
- [x] 复制译文、「已复制」、复制失败的提示；重新翻译或改原文后清掉「已复制」
- [x] 清空原文和译文
- [x] 没配密钥：说缺哪家的密钥、去哪里填；配好后提示自己消失
- [x] 出错：显示原因和重试；AI 服务停用时说「AI 服务当前不可用」
- [x] 原文、译文不写进状态、不写日志
- [x] Enter 翻译、Shift+Enter 换行，输入法组合中不触发（按键归主程序）
- [x] 快捷键打开翻译页（清单的 `opens_island`，主程序先弹岛）
- [x] 正在翻译页时再按快捷键就收起（`page::the_shortcut_folds_translation_when_it_is_already_there`）
- [x] 去填密钥时原文留着，最多一小时，回来点「重试」就行（`page::the_way_to_the_key_and_back_keeps_the_text`、`page::the_text_is_kept_while_the_settings_are_open_and_let_go_on_return`）
- [ ] 「去设置」打开 AI 服务的设置页：插件和主程序都接好了（假实现有测试 `page::the_way_to_the_key_and_back_keeps_the_text`、`page::settings_that_stay_shut_are_mentioned`），还没在真机上点过
- [x] 有内容时保持展开 `keepOpenWithContent`（走 `island/v1::hold`，`page::keep_open_with_content_holds_the_island_only_while_there_is_text`）
- [x] 独立翻译窗口，`translationTarget` 改叫 `openIn`，旧版选了窗口的搬过来；每次打开先清空，从译文条、组件带过来的除外；居中、留在用户放的地方、Esc 关 —— `page::its_own_window_starts_empty_each_time_but_keeps_what_was_handed_to_it`、`old::someone_who_used_the_old_window_keeps_it`
- [ ] 窗口里的剪贴板预览和空框按 Tab 粘贴（输入框没有接 Tab 的办法）
- [x] 岛内小组件、岛顶栏按钮、托盘「翻译」（`widget::*`、`page::header_button_opens_the_page_and_marks_when_open`、`page::open_command_is_listed_in_the_tray`；注：旧版首页布局里的 `"translate"` 小组件映射归 `app/migrate/src/widgets.rs`）
- [x] 旧设置搬过来：`fuyu-translation-settings` 的方向和三个开关（`pasteClipboardOnOpen`、`autoTranslate`、`keepOpenWithContent`）经 `legacy/v1` 搬入且不盖新版选择（假实现有测试 `old::*`；`shortcut`、`selectionShortcut`、`fuyu-settings.translationEnabled`、`fuyu-settings.translationTarget` 归主程序/未做独立窗口，未搬）
- [x] 旧版改过的快捷键（打开、划词、框选）由主程序搬过来，默认键不搬（`app/migrate/src/shortcuts/tests.rs`）
- 旧版的翻译开关 `translationEnabled` 和打开目标 `translationTarget` 在新版没有对应设置
- [ ] 旧设置搬迁在真主程序和真旧数据上跑过（没核实：只用假的 `legacy/v1` 跑过）

## 选中文字

- [x] 先取字再弹译文，不抢焦点；压成一行，停 8 秒
- [x] 管理员窗口、剪贴板存不全各有各的提示；上一次还在取时再按不理
- [x] 没选中字：普通窗口翻剪贴板里的文字；标了私密、像密钥、是图、是空的就说没有可翻译的文字
- [x] 终端、敏感应用、认不出前台程序时不翻剪贴板
- [x] 没配密钥时提示，原文留给翻译页
- [x] 新按的一次顶掉旧的，晚到的不覆盖
- [x] 译文带进翻译页：点「在翻译页打开」（岛跟着打开），或者弹着时打开空的翻译页
- [x] 译文可以改成出现在鼠标旁边（设置 `resultIn`，默认岛下一行），点它同样打开翻译页看全文；用户等了超过 10 秒没动时照平常的提醒出来 —— 有测试，没在真机上看过
- [x] 岛下浮条 `island.line`（`cx.put_line` / `cx.remove_line`，`peek::*`、`serve::other_plugins_show_a_translation`）

## 框选翻译

- [x] 框完识字再翻，译文同上；不动剪贴板，用完放掉截图
- [x] 没有字、Windows 没装识字语言、AI 服务停用、Mac 没有屏幕录制权限各有各的说法
- [x] 取消、别的插件正在框时什么都不做
- [x] 截图上原位翻译：在截图插件的工具条上（`plugins/screenshot/tests/translate.rs`）

旧版没有翻译历史，也没有朗读，新版不加。

## 旧版的修复提交

翻译这几个目录里标题带 fix 或 perf 的提交，一条不漏。

| 提交 | 内容 | 状态 |
|---|---|---|
| 126fb6a18 | 403 照服务写的原因分 | 新版没这回事（归 AI 服务插件） |
| d3eb2ca03 | 贴图、剪贴板预览用插件引擎 | 新版没这回事（都走 `translator/v1`） |
| 92cd5cd53 | AI 服务失败分原因说 | 有测试（照 `translator/v1` 给的话显示；分类归 AI 服务插件） |
| c4c24a968 | 显示哪条就打开哪条，晚到的旧结果不覆盖 | 有测试 |
| 20b3fba61 | 没人要结果了就停掉请求 | 有测试（停掉对 `translator/v1` 的调用；断开网络归 AI 服务插件） |
| d0be021f9 | 答完后断线仍算完整 | 新版没这回事（归 AI 服务插件） |
| 793ad077d | 长文不在 30 秒被掐断 | 新版没这回事（契约给 `translate` 写了 120 秒） |
| b47b5333d | 按用途选的服务 | 新版没这回事（归 AI 服务插件） |
| 828766c3d | .NET 清空剪贴板后再划词 | 新版没这回事（取字归 `app/system/input`） |
| 2aebf8dd0 | 不留所有者的程序之后换回旧剪贴板 | 新版没这回事（取字归 `app/system/input`） |
| 81487dc1f | 认不出写入者的复制不被旧内容盖掉 | 新版没这回事（取字归 `app/system/input`） |
| 8c5c1588d | 打开翻译窗口不卡死 | 已加条目（独立窗口还没有） |
| 68bb4e1fb | Mac 剪贴板同一时刻一个线程用 | 新版没这回事（归 `clipboard/v1`） |
| 1165f05d3 | Mac 上整份换回剪贴板 | 新版没这回事（取字归 `app/system/input`） |
| 2c7e7c13e | 打开时不填标了私密的内容 | 有测试 |
| bb6e1362e | 浏览器隐身窗口里照常翻 | 新版没这回事（取字归 `app/system/input`） |
| 6b72081d5 | 输入法组字时不抢回车 | 新版没这回事（主程序的输入框管） |
| 146dfd901 | 清空期间第二次请求拿到旧剪贴板 | 新版没这回事（取字归 `app/system/input`） |
| bf04009d5 | 标了私密的不拿来划词翻译 | 有测试（退回剪贴板那条路；取字那条归 `app/system/input`） |
| 998ca4e1d | 私密原内容被清空后不放回 | 新版没这回事（取字归 `app/system/input`） |
| 7fdd8fa77 | 程序只清空了剪贴板时继续等 | 新版没这回事（取字归 `app/system/input`） |
| ada53c75c | 晚到的复制撞上第二次请求 | 新版没这回事（取字归 `app/system/input`） |
| 1cc08cca6 | 第二个快捷键按着时暂停剪贴板历史 | 新版没这回事（取字归 `app/system/input`） |
| fb706fb5a | 复制的邮件不只存文字 | 新版没这回事（取字归 `app/system/input`） |
| 2f790e2f4 | 别的程序换了剪贴板时不翻旧内容 | 新版没这回事（取字归 `app/system/input`） |
| 02ed71f24 | 慢程序晚答两次 | 新版没这回事（取字归 `app/system/input`） |
| 9f52a1beb | 剪贴板存得慢不放弃 | 新版没这回事（取字归 `app/system/input`） |
| 9a8c3e96a | 晚到的复制也换回 | 新版没这回事（取字归 `app/system/input`） |
| bf6412a9d | 不用旧内容盖掉新内容 | 新版没这回事（取字归 `app/system/input`） |
| 3fbcc3e7d | 存不全的剪贴板不动 | 新版没这回事（取字归 `app/system/input`） |
| 0c39029a1 | 不向后来切到前台的窗口发复制键 | 新版没这回事（取字归 `app/system/input`） |
| 36347840b | 查不了标记就当私密 | 新版没这回事（取字归 `app/system/input`） |
| 67a103302 | 取的字不进剪贴板历史 | 新版没这回事（取字归 `app/system/input`） |
| 97dfce439 | 只存到附加信息不算存好 | 新版没这回事（取字归 `app/system/input`） |
| 4fca2ea10 | 隐私标记不分大小写 | 新版没这回事（取字归 `app/system/input`） |
| be53b8a71 | 大图识字 | 新版没这回事（归 `ocr/v1`） |
| 2268d4d4b | 管理员窗口不翻旧剪贴板 | 有测试 |
| 202f58b81 | 对终端不发 Ctrl+C | 新版没这回事（归 `app/system/input`）；终端里不退回剪贴板有测试 |
| 0e813dd08 | 流断在半路要报没写完 | 新版没这回事（归 AI 服务插件） |
| e45cec1a9 | 中英段间空行保留 | 新版没这回事（归 `translator/v1`） |
| b8f8842be | 监听重启后那一行不会一直留着 | 新版没这回事（横幅由主程序到时间收） |
| 2b6402572 | 引擎恢复后清掉错误 | 有测试 |
| 01cbf13cc | 重新翻译后清掉「已复制」 | 有测试 |
| fef027dfe | 取完字整份换回剪贴板 | 新版没这回事（取字归 `app/system/input`） |
| 7ee72d8d2 | meta.json 丢了只问一次 | 新版没这回事（归 AI 服务插件） |
| 5b39979db | 验证码不进剪贴板历史 | 新版没这回事（归剪贴板历史插件） |
| 2945ae40f | 密钥只发给保存时的地址 | 新版没这回事（归 AI 服务插件） |
| c031ab806 | 混合文字逐段判方向 | 新版没这回事（归 `translator/v1`） |
| 71702a91b | 按汉字比例判方向 | 新版没这回事（归 `translator/v1`） |
| e13eccb4b | 聚焦时不带着页面滚 | 新版没这回事（焦点归主程序） |
| aeb55aad0 | 语言列表用自己画的菜单 | 新版没这回事（主程序画下拉） |
| db3a8625d | 翻译命令换线程跑 | 新版没这回事 |
| 44f001381 | 设置窗口重新分组 | 新版没这回事（主程序画设置页） |
| 93dc5cd2b | Mac 编译警告 | 新版没这回事 |
| 1e1820d35 | 设置页按需加载 | 新版没这回事（主程序画设置页） |
| 8fcd7e158 | 设置里长说明收进图标 | 新版没这回事（主程序画设置页） |
