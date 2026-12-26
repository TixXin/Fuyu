# 行为清单

## 行为

- [x] 空着时也能拖进来；一次拖多少都行，但不超过上限；找不到的不放，说有几个（有测试）
- [x] 默认上限 100，能改 20–200；超了挤掉最早的并说明；置顶的不算（有测试）
- [x] 只记路径，不复制、不改、不删原文件（有测试：`user_files_on_the_shelf_are_never_deleted`）
- [x] 同一个文件再放一次移到最前面，不分大小写和斜杠方向，置顶不丢（有测试）
- [x] 置顶在前，其余按放进来的先后，一起拖进来的按拖的顺序（有测试）
- [x] 行上带着文件能拖出去；已失效、连不上的拖不了（有测试）
- [x] 已失效的变灰，能一下清掉；默认自动拿掉（有测试）
- [x] 连不上的写「连不上」，不清理（有测试）；同一个盘 30 秒内不再问由 `fs/v1` 管
- [x] 只在打开这一页和放进新文件时查，不在后台查（有测试）
- [x] 按天数自动清理（有测试）
- [x] 置顶的不自动拿掉，文件没了也留着变灰（有测试）。旧版开着「自动移除已失效」时连置顶的一起拿掉，这里照契约和产品文档改了
- [x] 拿掉、清空都能撤销 10 秒；清空先问一次（有测试）
- [x] 重启后还在；一条坏了不影响别的，坏的原样留着；整个读不出来时不当成空的（有测试）
- [x] 改显示的名字，文件本身不改名（有测试）
- [x] 复制文件、复制路径、打开、打开所在文件夹（有测试）
- [x] 转 PNG、JPG、WebP，不超过 50 MB；先写进自己的文件夹再改名过去，不盖已有的文件（有测试：`pictures_over_fifty_mb_are_refused_for_conversion_and_skipped_for_thumbnails`）
- [x] 打包放在第一个文件旁边；漏掉的点名，最多三个再加总数；超过限制说清楚（有测试）
- [x] 转图、打包能停下（有测试）
- [x] 本机图片画小图，一次做一张；条目拿掉、撤销过期后删掉；启动时清掉没主的（有测试）
- [x] 列表和网格；按住空格看大图和完整路径（有测试）
- [x] 收起时显示数量，能关（有测试）
- [x] `file-shelf/v1`：`list`、`add`（一次 20 个）、`changed`（有测试：`other_plugins_can_put_files_here`、`service_list_and_clean_timer_and_filter_tabs_and_peek_thumbnail_work`）
- [x] 拖到别的程序里放下以后从列表里拿掉，能撤销、能关；置顶的留着；按 Esc 取消的不拿（有测试）
- [ ] 真机：拖到资源管理器、聊天窗口、浏览器各一次，放成了才拿掉；拖到收不了文件的地方不拿
- [x] 「拖入文件时自动展开」：清单里写了 `takes_files = true`，拖到收起的岛上翻到这一页收下，开关在主程序设置「展开与收起」里（`the_page_says_it_takes_files_dragged_onto_the_island`、`files_dropped_when_closed_or_in_grid_or_with_duplicates_land_cleanly`；主程序那半用假插件测，`app/fuyu/tests/bridge/files.rs`）；真的拖还没试
- [ ] 双击打开或在文件夹里显示：`sdk/view/src/list.rs` 的 `Row` 只有一个 `on` 动作、没有 `on_double`，`app/kit/src/list/mod.rs` 也不看 `ClickEvent::click_count()`（多选列表里若给行填 `on`，单击就会直接触发而没法单击点选），现在走右侧按钮和菜单
- [x] 在文件夹里选中这个文件：选了几个就一起选中，不在同一个文件夹的各开一个窗口，最多 10 个；文件都没了就只打开文件夹（有测试）
- [ ] 真机：点「打开所在文件夹」，资源管理器里选中的是不是这几个
- [ ] 不是图片的文件用系统图标：插件已按扩展名交 `IconSource::FileType(扩展名)`（有测试），但 `app/kit/src/icon/mod.rs` 的 `file_icon` 现在画的是内置分类 SVG 图标，还没调系统接口取系统图标
- [x] 网格里也能就地改显示的名字：菜单里点「重命名」或按 F2，回车留下、Esc 不改（`the_shelf_outlives_a_restart`，宫格 `a_cell_is_renamed_in_its_place`）；Windows 上看过
- [x] 截图卡片和历史上的「放进文件中转」：通过 `screenshot.actions/v1` 登记 `shelf`，拷进本插件 `shots/`（重名加 `_2`），条目拿掉且撤销过期后删自有副本、绝不删用户文件（`tests/shots.rs`）
- [ ] 快速查看（Mac）、系统分享：还没有对应的系统能力
- [x] 桌面组件：支持 `s`、`m`、`l`、`w` 和组件设置；小的一格显示有几个文件（英文分单复数；因 1×1 窄格放图标会截断文字，不叠放 3 个图标），一次拖出全部还在的；大的按 40 行高列出放得下的几个（只够两行时直接放两个文件），能打开和打开所在文件夹，剩下的写「还有 N 个」；都能拖进来、点一下打开文件中转，与岛页提示互不清空（`tests/widget.rs`）；小的一格在 Windows 上看过，拖进来主程序还没接
- [ ] 悬停卡片：还没有
- [ ] 任务栏：还没有
- [ ] 托盘：还没有
- [ ] 贴边收起时拖到露出的那条边：归主程序
- [x] 把旧版的列表和设置搬过来：从旧版家目录 `file-shelf.json`（坏了退回 `.bak`）分批读取条目，保留顺序、置顶、时间、改过的显示名，按 `fuyu-file-shelf-layout` 和 `fuyu-settings` 搬入布局与设置，只搬一次、不改旧文件（`tests/old.rs`）

## 旧代码的修复

- [x] bb6d9dee8：拔盘不删条目（有测试）；照片按 EXIF 转正由 `image/v1` 管
- [x] bb6d9dee8：多选拖出只拿掉真的拖走的（有测试）
- [x] bb6d9dee8：设置没到之前先裁掉列表（新版设置和状态一起到；搬旧列表时也先按搬入的上限设好再裁，`a_five_thousand_item_old_list_is_read_in_chunks_paced_and_trimmed_by_imported_cap`）
- [x] afa455d55：坏了、读不了的列表不当成空的盖掉（有测试）
- [x] c73eecd4f：解码前先看图片尺寸（归 `image/v1`）；超过 50 MB 的不送去转（`pictures_over_fifty_mb_are_refused_for_conversion_and_skipped_for_thumbnails`）
- [x] aaa3041c7、285356d56：打包保留权限、链接怎么打包（归 `archive/v1`）
- [x] fcfb21d69：打包漏掉的点名，一个读不了不拖垮整包（有测试）

## 大小

`plugin.wasm` 613128 字节（约 598.8 KiB；改前 696545 字节）。接入 `screenshot.actions/v1` 和 `legacy/v1` 的同时，在 `src/services.rs` 里用 `service!` 只声明实际调用的方法，省掉未用接口的虚表与反序列化代码，比改前少 83417 字节。

## 真机

- [ ] 真机：从资源管理器、桌面、聊天窗口往页里和收起的岛上拖
- [ ] 真机：选中三行一起拖到资源管理器和聊天窗口
- [ ] 真机：拔 U 盘、断网络盘，页面不卡，写「连不上」
- [ ] 真机：小图在浅色下好不好看（深色的列表和网格在 Windows 上看过，没问题）
