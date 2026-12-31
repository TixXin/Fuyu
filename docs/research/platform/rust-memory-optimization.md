# Rust 桌面程序的内存优化

Rust 桌面程序的内存大头通常不在 Rust 代码本身，而在窗口画面（整窗大小的缓冲，透明处也照样占）、解码后的图片和常驻不放的缓存。
对 Fuyu Next 最值得做的是：岛收起和窗口隐藏时缩小或释放画面，让大图按显示尺寸解码、用完就放，拼音词库不要整个搬进内存。
动手前要先用正式构建重新量，因为手上的 366 MB 是开发版启动 7 分钟的读数，不能直接和 Mac 180 MB、Windows 200 MB 的目标比。
最常见的误区是以为改编译选项或换内存分配器能省很多：没有一路查到编译选项降常驻内存的实测，换分配器往往没用甚至更费。
第二个误区是把刚操作完的读数当成占用：Mac 释放的大块要过几秒才可能回收，Windows 清工作集只是让读数好看。

> 日期：2026-12-30。问题：Rust 桌面程序的常驻内存还能怎么降，哪些适用于 Fuyu Next。范围：6 路联网调研（系统厂商与库的官方文档、GitHub 的 PR 和 issue、开源项目源码、博客），部分结合只读看代码；没有编译，除注明外没有实测浮屿。

读表说明：

- 「结论」四种：**做**、**已做到**、**再看**（有条件或要先量）、**不做**。「做」是调研时给出的建议，代码之后可能已经改过。
- 「推算」「推断」是按代码或尺寸算的、没实测；「自测」是项目或文章作者自己量的。
- Fuyu Next 现状数字（开发版，Mac）：合计 366 MB，峰值 442 MB；IOSurface 102 MB / 25 块，IOAccelerator 52 MB，graphics unmapped 53 MB，活着的堆约 102 MB，插件进程 19 MB。

## 画面与显存

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| 岛收起时缩小窗口，至少去掉 1200×760 点的保底；展开前先放大 | 画面内存 = 宽×高×4 字节×张数，和画了什么无关 | 推算：2 倍屏每张 14.6 MB，2 到 3 张约 29–44 MB（占 102 MB IOSurface 四成多）；Windows 1.25 倍缩放约 23 MB（估算）。GPUI 提问者实测：关窗 24 MB、400×300 窗口 28 MB、1200×800 窗口 55 MB。CushtyUI 同尺寸 2 倍屏一层三块 41 MB | **做**。先降保底；收起后缩窗可能闪帧、影响展开动画和定位，一路认为要用户定 | [gpui #13](https://github.com/zed-industries/gpui/issues/13)、[CushtyUI #23](https://github.com/Geevo/CushtyUI/issues/23)、[drawableSize](https://developer.apple.com/documentation/quartzcore/cametallayer/drawablesize)、[WezTerm #7283](https://github.com/wezterm/wezterm/pull/7283) |
| Mac：窗口隐藏约 30 秒后把画面尺寸设成 1×1 再立刻设回 | 只隐藏窗口不会释放画面缓冲 | Telegram 的 GPUI 分支自测：51 → 28 MiB，不处理时 33 秒内系统最多还 1 MiB。Ghostty 自测（1 可见加 20 隐藏标签）：IOSurface 309 → 15 MB，重建平均 0.43 ms。反例 Rune：133.5 → 133.4 MB。gpui-kit（M4 Pro）：空闲 60 秒不下降 | **做**。不用改 GPUI，真机看再显示时闪不闪 | [Telegram gpui #2584](https://github.com/TelegramMessenger/gpui/pull/2584)、[Ghostty #14017](https://github.com/ghostty-org/ghostty/pull/14017)、[Rune #161](https://github.com/anomalyco/rune/issues/161)、[gpui-kit #3946](https://github.com/longbridge/gpui-kit/issues/3946) |
| 释放画面避开三个坑：不清空图层内容；过一会儿再换一次尺寸；恢复要在显示前同步做 | 否则白屏，或留下一两块放不掉 | Rune、ClipCraft：清空内容后一直白屏；ClipCraft 2 倍屏常剩 8.4 MB。mygo 自测：2 秒后补缩一次，IOSurface 23 → 12 MB。RusticDL 省量没测 | **做**（和上一条一起） | [Rune #9708](https://github.com/anomalyco/rune/issues/9708)、[Rune #9691](https://github.com/anomalyco/rune/pull/9691)、[ClipCraft #444](https://github.com/MurilloMaia/clipcraft/pull/444)、[mygo #601](https://github.com/lang315/mygo/pull/601)、[RusticDL #229](https://github.com/JustNak/RusticDL/pull/229) |
| 长期不用的隐藏窗口直接销毁 | 画面、字形图集、缓冲一起还掉 | Loom：全屏隐藏窗口约 156 MB、聊天窗约 80 MB、小窗约 8 MB。dbflux 自测（M1 Pro）：关掉的窗口没释放时每个多留 30–50 MB，开关六次约 170 MB | **已做到**大部分。再核岛长期隐藏时有没有销毁、把手和贴图窗口 | [dbflux #1032](https://github.com/0xErwin1/dbflux/pull/1032)、[Loom #2801](https://github.com/TelegramMessenger/Loom/pull/2801) |
| 画面缓冲张数 3 → 2（Mac） | 每个窗口少三分之一画面内存 | 推算：1200×760 点 2 倍屏约省 14 MB。证据矛盾：gpui-kit 一处报固定 3 张空闲多占 30–40 MB，另一处设成 2 仍有 3 张、71 MB。没找到别人的前后数字 | **再看**。先缩窗口；只考虑很少动画的小窗，改完量帧率 | [Apple 文档](https://developer.apple.com/documentation/quartzcore/cametallayer/maximumdrawablecount)、[gpui-kit #3858](https://github.com/longbridge/gpui-kit/issues/3858)、[gpui #728](https://github.com/zed-industries/gpui/pull/728)、[Zed 月报](https://zed.dev/blog/this-month-in-gpui-2026-11) |
| 升级 GPUI，给空闲文字缓存封顶 | 旧版每个小数字号都留一份字宽表，缓存不缩回；中文加缩放动画正好命中 | 上游作者自测：排过 8192 种文字后旧版一直留 14336 条容量，新版 3 帧后回到 128 到 1024；没量实际内存 | **做**。只升到含该修复的提交风险小；升到最新要跨 162 个提交 | [gpui #767](https://github.com/zed-industries/gpui/pull/767) |
| 字形和字体缓存有上限；不要随动画逐帧改字号 | 每个新字号都往图集加一批字形 | 源码读到的上限：字形位置 65536 条、每窗口 16384、Mac 字体 256 | **已做到**（上限）；动画用整体缩放 | [gpui #766](https://github.com/zed-industries/gpui/pull/766)、[Zed #67659](https://github.com/zed-industries/zed/pull/67659) |
| 图集起步 1024 改 512 | 第一张小图就占 4 MiB，每个窗口各一套 | 上游作者自测：8 张 48×48 图 4 → 1 MiB，超过约 100 张反而多 1 MiB。截至 12-30 未合并 | **再看**。等合入，不自己维护分支 | [gpui #949](https://github.com/zed-industries/gpui/pull/949)、[Zed #67483](https://github.com/zed-industries/zed/pull/67483) |
| 绘制实例缓冲池空闲时收缩 | Mac 和 Windows 上都只涨不缩 | 读源码：起步 2 MB，涨到上限 256 MB 内不缩回；没有实测 | **再看**。日志里出现扩容记录再改 | [GPUI 源码](https://github.com/zed-industries/gpui/blob/b2d677057d67ae3c649e94a4115e660d85068bf9/crates/gpui_renderer_metal/src/metal_renderer.rs) |
| Windows 关窗后立刻归还显存 | 旧版要等别的窗口刷新才还 | 修复作者自测，开关 8 次：AMD 780M 80.6 → 52.0 MB，RTX 4050 84.1 → 60.7 MB | **已做到**（锁定版本已带），关掉就销毁在 Windows 有效 | [gpui #707](https://github.com/zed-industries/gpui/pull/707)、[gpui #392](https://github.com/zed-industries/gpui/issues/392) |
| Windows：隐藏 30 秒后释放交换链和深度缓冲 | 三块整窗缓冲加一张深度图 | Telegram 分支自测（RTX 3080 Ti，2464×1320）：专用显存 58.09 → 18.33 MiB，总提交 60.18 → 20.42 MiB，恢复首帧 7.50 ms（一组数据）。RusticDL 作者估计省 40–60 MiB | **再看**。必须改 GPUI，维不维护补丁要用户定 | [#2588](https://github.com/TelegramMessenger/gpui/pull/2588)、[#2757](https://github.com/TelegramMessenger/gpui/pull/2757)、[RusticDL #209](https://github.com/JustNak/RusticDL/pull/209) |
| Windows 闲置时调显卡驱动的 Trim | 驱动丢掉内部缓冲，下次首帧稍慢 | 没有 Trim 单独的数字。Telegram 分支自测（RTX 5070，Trim、收缩缓冲、清字体缓存合计）：总显存 53.5–58.3 → 14.4–19.0 MB，私有内存 167–179 → 125–132 MB | **再看**。和上一条一起评估；超过 10 MB 再提 | [Trim 文档](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgidevice3-trim)、[#2852](https://github.com/TelegramMessenger/gpui/pull/2852)、[翻转模型](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model) |
| Windows 字形合并上传 | 部分驱动每次上传都留一页私有副本 | Surface Laptop 7（Adreno）只画文字多 150 MB；Intel 加 RTX 3050 上 74.61 对 74.51 MiB，几乎没变 | **再看**。ARM 机器反馈内存高时先怀疑这里 | [gpui #110](https://github.com/zed-industries/gpui/issues/110)、[gpui #351](https://github.com/zed-industries/gpui/pull/351) |
| 玻璃材质只建当前用的一种，不用就拆 | 模糊主要由系统合成，少建少占 | 没找到每窗口占多少。invar 清浮层时 7.12 → 2.39 MB，主要来自画面，不算玻璃的开销 | **已做到** | [NSVisualEffectView](https://developer.apple.com/documentation/appkit/nsvisualeffectview)、[invar #1430](https://github.com/AFK-surf/invar/pull/1430) |

## 图片

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| 壁纸和材质图按显示尺寸解码，只留当前材质，离开页面就放 | 占用 = 宽×高×4，和文件大小无关；上传后内存和显存各一份 | 推断（数值吻合，未用调用栈核实）：16384 KB = 2048²×4，10000 KB = 1600²×4，6400 KB = 1280²×4，合计约 32 MB；11712 KB = 2048×1464×4。2048×1280 图 10.5 MB，长边 1280 是 4.1 MB。只缩小长边 2048 这一项收益有限，多张模糊图更值得改 | **做**。模糊图存小图让显卡放大，看有没有色带。只影响开着设置或用材质时 | [boring.notch #1260](https://github.com/TheBoredTeam/boring.notch/issues/1260)、[GPUI assets](https://github.com/zed-industries/gpui/blob/b2d677057d67ae3c649e94a4115e660d85068bf9/crates/gpui/src/assets.rs)、[image_atlas](https://github.com/zed-industries/gpui/blob/b2d677057d67ae3c649e94a4115e660d85068bf9/crates/gpui/src/window/image_atlas.rs)、[Zed #67995](https://github.com/zed-industries/zed/issues/67995) |
| JPEG 按目标尺寸缩小解码 | 不先铺满全尺寸像素，降峰值（不降闲置） | 推算：1600 万像素转换时约 48 + 64 = 112 MB，且允许两张同时解；1/2 解码约 28 MB。Firefox 补丁作者自测 26.33 对 87.66 MB（数字取自搜索摘要，节选里没看到）。没找到解码库自己的实测 | **做**。注意方向信息、CMYK、边缘瑕疵 | [zune-jpeg](https://docs.rs/crate/zune-jpeg/0.5.19)、[image 解码器](https://docs.rs/crate/image/0.25.10/source/src/codecs/jpeg/decoder.rs)、[Firefox 2033250](https://bugzilla.mozilla.org/show_bug.cgi?id=2033250) |
| 先缩小再转 RGBA | 避免两份整图同时存在 | 推算，无外部实测 | **做** | [image Limits](https://docs.rs/image/0.25.10/image/struct.Limits.html) |
| 图集里闲置图片自动回收，上限 64 MiB | 动图和反复新建的图片不再只增不减 | 上游：修前动图每几帧漏 64 MiB，一小时到 8.4 GiB；另一报告约 29 MB/s 增长。上限是每个窗口各算，下一帧才淘汰 | **已做到**。自己的大图仍要主动释放 | [Zed #67659](https://github.com/zed-industries/zed/pull/67659)、[Zed #67995](https://github.com/zed-industries/zed/issues/67995)、[Zed 月报](https://zed.dev/blog/this-month-in-gpui-2026-11) |
| 图片要有主人，不对用户图片直接按路径显示 | 按路径显示的解码结果进全局缓存，要手动删 | Zed 自测：10 个会话各一张 1920×1080 图关掉后，修前堆里还剩 82.5 MB，修后 0 | **已做到**（自己管图片，64 MB 上限、没人用 20 秒清掉；插件不发时上限可考虑降到 32 MB） | [Zed #67824](https://github.com/zed-industries/zed/pull/67824)、[相关提交](https://git.secluded.site/zed/commit/e57285fe3971404c041f13c80db1ec97adb7b493)、[Zed #27414](https://github.com/zed-industries/zed/issues/27414) |
| SVG 不加载系统字体库；单色图标用 svg() 显示 | 单色图标每像素 1 字节，图片方式是 4 字节还留解析树 | 只有载入 898 个字体约 9 毫秒的耗时，没找到内存实测 | **已做到**。代价是插件 SVG 里的文字可能画不出 | [fontdb](https://codebrowser.dev/slint/crates/fontdb/src/lib.rs.html)、[usvg](https://lib.rs/crates/usvg/features) |

## 堆与分配器

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| 换 mimalloc、jemalloc、snmalloc | 有人指望它少碎片、还内存 | 旧版浮屿自测：Windows 上 mimalloc 多提交约 130 MB，去掉后主进程 150–161 → 22–24 MB。Rust 编译器贡献者 Windows 测（已提交）：jemalloc 686、mimalloc v2 920、v3 846、系统堆 661 MiB（慢约 11%）。Zed 默认改回系统分配器。活着的内存换分配器也不会变少 | **不做**，保持系统分配器 | [perf-book](https://nnethercote.github.io/perf-book/build-configuration.html)、[Zed #7140](https://github.com/zed-industries/zed/pull/7140)、[Zed #11293](https://github.com/zed-industries/zed/pull/11293)、[rust #138764](https://github.com/rust-lang/rust/pull/138764)、[mimalloc #1042](https://github.com/microsoft/mimalloc/issues/1042)、[tikv-jemallocator](https://docs.rs/crate/tikv-jemallocator/latest)、[后台线程](https://docs.rs/caco3-web/0.6.1/src/caco3_web/jemalloc/init.rs.html)、[jemalloc](https://github.com/jemalloc/jemalloc)、[snmalloc-rs](https://docs.rs/crate/snmalloc-rs/0.2.24) |
| Mac：用环境变量让系统不囤已释放的块（MallocSpaceEfficient=1 或 MallocLargeCache=0） | 默认会留着已释放的大块备用 | 调研机实测（macOS 27.2.1，Python，3 次）：释放 40 MB 后默认仍 48.1 MB，加变量回到 4.4 MB，空进程 8.1 对 4.4 MB。自测：prism 卸载后 502 → 11 MB（载入慢 11%，1 次）；pathologist 峰值降 26–30%、慢 4.5–7.7%；o8 39 → 30 MB；Waffle 留着的大块 215–295 → 13 MB | **再看**。插件进程可先加；主进程先量「空着没还」超过 10 MB 再加；别传给用户的子程序。属于未公开承诺的行为 | [libmalloc](https://github.com/apple-oss-distributions/libmalloc/blob/main/src/malloc.c)、[thresholds](https://github.com/apple-oss-distributions/libmalloc/blob/main/src/thresholds.h)、[prism #537](https://github.com/shoedog/prism/pull/537)、[pathologist #178](https://github.com/Last-Humans-Coding-Under-White-Nights/pathologist/pull/178)、[o8 #6780](https://github.com/o8-run/o8/pull/6780)、[Waffle #175](https://github.com/frstycodes/waffle/pull/175) |
| Mac：大块分配走 mmap 的自定义分配器 | 释放即归还 | 自测：velocity 关 50 MiB 文件后 145 → 70 MiB；flashtex 空文档 88–93 → 44–45 MB | **再看**。大头是活着的图片，要自己写 unsafe | [velocity #36](https://github.com/mini-zoro/velocity/pull/36)、[flashtex #1755](https://github.com/flash-tex/flashtex/pull/1755) |
| Windows 用 Segment Heap | 一般降低堆占用 | 微软称 Edge 早期最多降 27%；Chromium 后因 CPU 变差默认关。没找到 Rust 桌面程序前后数字 | **已做到**（GPUI 清单自带；另一路只搜了自家目录没搜到）。在正式版 exe 里核一次 | [应用清单](https://learn.microsoft.com/en-us/windows/win32/sbscs/application-manifests)、[Mozilla 1646819](https://bugzilla.mozilla.org/show_bug.cgi?id=1646819)、[Mozilla 1647009](https://bugzilla.mozilla.org/show_bug.cgi?id=1647009)、[GPUI 清单](https://github.com/zed-industries/gpui/blob/b2d677057d67ae3c649e94a4115e660d85068bf9/crates/gpui_platform_windows/resources/gpui.manifest.xml) |
| Windows 主动整理堆（HeapOptimizeResources） | 能还的页还掉 | 只说明对旧的低碎片堆有效，没找到 Segment Heap 上的实测 | **再看**。关设置窗后试一次，有几 MB 才接 | [微软文档](https://learn.microsoft.com/en-us/windows/win32/api/heapapi/nf-heapapi-heapsetinformation)、[Mozilla 1553296](https://bugzilla.mozilla.org/show_bug.cgi?id=1553296) |
| 系统内存紧张时统一清缓存 | 丢掉可重建的图片和预览 | 没找到能省多少；不降平时闲置读数 | **再看**，排在画面之后 | [WebKit 处理](https://webkit.googlesource.com/WebKit/+/e7faecc4fcb24350646e1305ac734c97b2abfc44/Source/WTF/wtf/cocoa/MemoryPressureHandlerCocoa.mm)、[WebKit 171289](https://bugs.webkit.org/show_bug.cgi?id=171289)、[低内存通知](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-creatememoryresourcenotification) |
| Mac 长期线程每轮套 autoreleasepool | 否则临时对象攒到线程结束 | 旧版浮屿：修好它和图标等问题后主进程 458 → 91 MB | **做**。多数已套，补壁纸读取两处；省量没数字 | [Apple 文档](https://developer.apple.com/documentation/foundation/nsautoreleasepool)、[开发者论坛](https://developer.apple.com/forums/thread/716261) |

## 数据结构与缓存

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| 拼音词库不要整个搬进堆；设置项拼音编译时算好或首次搜索再建 | 第一次用就把字典建进内存且永不释放；静态表系统可随时丢页 | 按库源码估算（未实测）：约 3.8 MB，其中 16 字节小块约 28600 个（现状共 65558 个）。解释不了 16 MB 大块 | **做** | [store.rs](https://docs.rs/crate/pinyin_pro/3.29.4/source/src/store.rs)、[segmentit.rs](https://docs.rs/crate/pinyin_pro/3.29.4/source/src/segmentit.rs) |
| 重复字符串只留一份，长期不变的用紧凑类型 | 少分配、少容量浪费 | 自测：Statsig 常驻约 350–450 → 约 40 MB（62 MB 配置，同一批字符串存了几千份）；Cloudflare 每条缓存 953 → 420 字节，p99 常驻 9.3 → 5.3 GB。服务端场景 | **做**在拼音上（同上），不全仓改 | [Statsig](https://statsig.com/blog/profiling-server-core-how-we-cut-memory-usage)、[Cloudflare](https://blog.cloudflare.com/dns-cache-memory-optimization-1111/) |
| 小字符串内联或借用 | 几个字母也占一个至少 16 字节的块 | 一位作者用自写估算（非进程实测）：驻留后 1531 → 529 → 86 MB，数据重复度远高于浮屿 | **再看**。只改搜索索引热点，预计不到 1 MB | [smol_str](https://docs.rs/smol_str/latest/smol_str/)、[perf-book 堆](https://nnethercote.github.io/perf-book/heap-allocations.html)、[interning](https://gendignoux.com/blog/2025/03/03/rust-interning-2000x.html) |
| 长期持有的 Vec/String 收掉多余容量 | 翻倍增长最坏一半是空的 | 没有通用数字 | **已做到**关键处 | [perf-book 类型大小](https://nnethercote.github.io/perf-book/type-sizes.html)、[perf-book 堆](https://nnethercote.github.io/perf-book/heap-allocations.html) |
| 枚举里的大变体装进 Box | 枚举按最大变体占位 | GPUI 的例子省的主要是复制，不是常驻内存 | **再看**。插件恢复、SDK 发布前量一次界面树节点 | [perf-book 类型大小](https://nnethercote.github.io/perf-book/type-sizes.html)、[Zed 月报](https://zed.dev/blog/this-month-in-gpui-2026-11) |
| 大 JSON 不落成通用 Value，用结构体或原样转发 | Value 小块多 | 用户自测：8683 KB JSON 转 Value 增加 98484 KB；另一人 4.64 MB 对 14.56 MB | **已做到**。设置只有几 KB | [serde_json #635](https://github.com/serde-rs/json/issues/635)、[RawValue](https://docs.rs/serde_json/latest/serde_json/value/struct.RawValue.html) |
| 长寿的表要有上限和删除路径 | 漏删或换成无上限缓存会一直涨 | WezTerm 未合入 PR 描述：几小时到几天涨到几 GB | **再看**。大多有界，通知记账表补一处删除（影响很小） | [WezTerm #7704](https://github.com/wezterm/wezterm/pull/7704)、[broadcast](https://docs.rs/tokio/latest/tokio/sync/broadcast/index.html) |
| 不在绘制过程外创建界面元素（AnyElement） | 会进一个永远不清的内存区，连带图片、字符串不释放 | 上游 issue（12-26，未修）有 release 复现测试 | **做**。规矩写进开发规范：存数据或闭包，不存元素。没发现确定的违规 | [gpui #1119](https://github.com/zed-industries/gpui/issues/1119) |
| 避免引用循环，用泄漏检测跑测试 | 互相持有就永远不释放 | 无数字 | **再看**。重点测设置窗开了再关（持有几十 MB 图片） | [std Rc](https://doc.rust-lang.org/std/rc/index.html)、[GPUI 测试文档](https://github.com/zed-industries/gpui/blob/b2d677057d67ae3c649e94a4115e660d85068bf9/docs/src/concepts/testing.md) |

## 异步与线程

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| tokio 工作线程写小 | 默认等于 CPU 核数 | 默认值：阻塞线程上限 512（用到才建，闲 10 秒退出），栈 2 MiB | **已做到**（常驻运行时 1–2 个线程） | [tokio Builder](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html) |
| 逐个调小线程栈 | 以为每线程占 2 MB | Windows 上 2 MB 只是预留地址，不算提交 | **不做**，收益小还可能爆栈 | [微软文档](https://learn.microsoft.com/en-us/windows/win32/procthread/thread-stack-size)、[Rust 标准库](https://github.com/rust-lang/rust/blob/master/library/std/src/sys/thread/windows.rs) |
| rayon 全局线程池限到 2–4 | 默认按逻辑 CPU 数开 | 没找到闲置线程占多少 | **再看**。先在运行的程序上数线程 | [rayon](https://docs.rs/rayon/latest/rayon/struct.ThreadPoolBuilder.html) |
| 无界队列留意堆积；「变了」类消息合并 | 接收端慢就无限涨 | 用户现象，没给字节数 | **再看**。插件恢复前给收件箱加字节上限 | [Rust 论坛](https://users.rust-lang.org/t/unbounded-channel-memory-never-goes-down-is-this-expected/134120) |
| 任务绑定主人 | 丢掉句柄任务照跑，抓住的数据不放 | 维护者：多数 tokio「泄漏」其实是分配器没归还 | **已做到**主要路径；抽查几处没留句柄的任务 | [JoinHandle](https://docs.rs/tokio/latest/tokio/task/struct.JoinHandle.html)、[tokio #4406](https://github.com/tokio-rs/tokio/issues/4406) |
| 大 future 装箱 | 嵌套 async 体积成倍涨 | Rust 项目目标页例子：64 KB 数组嵌套 4 层超过 1,000,000 字节。没找到桌面程序省了多少 | **再看**，不专门立项 | [Rust 目标](https://goals.rust-lang.org/2026/async-future-memory-optimisation.html)、[tokio #6692](https://github.com/tokio-rs/tokio/pull/6692) |
| 正确使用 tracing 的 span | 守卫跨 await 会让 span 一直涨 | OneSignal 自测约 17 GiB（本该不到 1 GiB）；fly.io 修后约 50 MB | **已做到**（自己的代码没用 tracing） | [OneSignal](https://onesignal.com/blog/solving-memory-leaks-in-rust/)、[fly.io](https://fly.io/blog/rust-memory-leak/) |

## 嵌入组件（wasmi、SQLite、网络、Node）

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| wasmi 每个插件一个引擎，不共享 | 引擎里的函数只增不减，停掉插件收不回 | 官方没给数字 | **已做到**。别「优化」成全局引擎 | [wasmi 2.0 博客](https://wasmi-labs.github.io/blog/posts/wasmi-v2.0/)、[源码](https://docs.rs/crate/wasmi/2.0.6/source/src/engine/code_map/mod.rs) |
| wasmi 惰性翻译 | 没调用的函数不占翻译后内存 | 第三方 toywasm 实测（MacBook Pro 2018，约 20 MB 模块）：峰值 61.0 → 49.3 MB | **已做到**（默认值） | [startup.csv](https://github.com/yamt/toywasm/blob/master/benchmark/startup.csv)、[更新日志](https://github.com/wasmi-labs/wasmi/blob/main/CHANGELOG.md)、[config.rs](https://docs.rs/crate/wasmi/2.0.6/source/src/engine/config.rs) |
| 换 wasmtime | 跑得快但编译占内存 | 同一第三方实测峰值：wasmi 49.3、wasm3 35.1、wasmtime 首次 554.5、有缓存 202.7 MB（含编译，不等于常驻，没注明版本） | **不做** | [startup.csv](https://github.com/yamt/toywasm/blob/master/benchmark/startup.csv)、[startup.md](https://github.com/yamt/toywasm/blob/master/benchmark/startup.md) |
| 插件内存靠上限、少量增长余量、闲置时整个丢掉 | wasm 内存只能变大不能缩小 | 浮屿自测改增长策略：1 到 32 MB 增长 11 → 54 ms（按需精确分配要 1.47 s） | **已做到**。升级 wasmi 要重做补丁 | [Zulip](https://bytecodealliance.github.io/zulip-archive/stream/217126-wasmtime/topic/how.20to.20discard.20memory.20in.20wasmtime.3F.html)、[design #1397](https://github.com/WebAssembly/design/issues/1397) |
| 跟进 wasmi 新版 | 下一版减少带数据段模块的内存 | 日志没给整体省多少 | **再看**，等发布 | [更新日志](https://github.com/wasmi-labs/wasmi/blob/main/CHANGELOG.md) |
| SQLite 闲下来释放页缓存 | 把缓存还给堆，忙时不变慢 | 没找到释放后下降多少 | **做**，可等插件恢复时 | [db_release_memory](https://www.sqlite.org/c3ref/db_release_memory.html)、[shrink_memory](https://www.sqlite.org/pragma.html#pragma_shrink_memory)、[rusqlite](https://docs.rs/rusqlite/0.42.0/rusqlite/struct.Connection.html#method.release_memory) |
| 调小每个连接的页缓存 | 上限按连接算 | 默认每连接最多 2048000 字节；推算 8 个插件都开满约 16 MB | **再看**，优先级低；检索库先量速度 | [cache_size](https://www.sqlite.org/pragma.html#pragma_cache_size)、[malloc](https://www.sqlite.org/malloc.html) |
| 限制 WAL 日志文件大小 | 主要省磁盘 | 本机开发版最大 1.67 MB | **再看**，别当内存优化 | [journal_size_limit](https://www.sqlite.org/pragma.html#pragma_journal_size_limit)、[WAL](https://www.sqlite.org/wal.html) |
| SQLite 开 mmap、设全局软上限 | 以为能省 | 没找到小库场景降低占用的实测 | **不做** | [mmap](https://www.sqlite.org/mmap.html)、[malloc](https://www.sqlite.org/malloc.html) |
| HTTP 客户端复用，收紧空闲连接 | 连接池和加密配置不重复建 | rustls 每会话约 27 KB（2019 年，较旧）；单个客户端占多少没找到 | **再看**。主客户端已复用；远程图片别每张新建 | [reqwest](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html)、[rustls 测量](https://jbp.io/2019/07/02/rustls-vs-openssl-memory-usage/) |
| Node 宿主主线程也设堆上限 | 工作线程的限制管不到主线程 | V8 的精简模式让网页堆平均少 22%（2019 年网页数据，会拖慢） | **再看**，插件恢复后；不用精简模式 | [Node CLI](https://nodejs.org/api/cli.html#--max-semi-space-sizesize-in-mib)、[worker_threads](https://nodejs.org/api/worker_threads.html)、[V8 Lite](https://v8.dev/blog/v8-lite) |

## 构建配置

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| 发布配置写进 Cargo.toml，加 codegen-units=1 | 任何人编的发布版都和出包一致；主要减小体积和代码页 | 一位作者单项目：56 → 40 MB，再加 LTO 38 MB，编译 2 分 10 秒 → 5 分 16 秒。都是文件大小，不是内存 | **做**。注意 CI 时限 | [Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)、[perf-book](https://nnethercote.github.io/perf-book/build-configuration.html)、[Zed Cargo.toml](https://raw.githubusercontent.com/zed-industries/zed/main/Cargo.toml)、[dev.to](https://dev.to/ninadmhatre/rust-cargo-release-flags-or-codegen-options-398j) |
| 加一个带符号的测量配置 | 优化和正式版一样，但能看到函数名 | 无 | **做** | [perf-book](https://nnethercote.github.io/perf-book/build-configuration.html)、[Zed Cargo.toml](https://raw.githubusercontent.com/zed-industries/zed/main/Cargo.toml)、[Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html) |
| 资源编进程序（include_bytes） | 只读页，用到才读入，系统可丢；占内存的是解码后的副本 | 无 | **已做到** | [footprint 手册](https://keith.github.io/xcode-man-pages/footprint.1.html)、[WWDC22](https://developer.apple.com/videos/play/wwdc2022/10106/) |
| Windows 延迟加载不常用 DLL | 省 DLL 的私有数据和初始化分配 | 没找到按 MB 的实测 | **再看**。已有一部分，量了再加 | [延迟加载](https://learn.microsoft.com/en-us/cpp/build/reference/linker-support-for-delay-loaded-dlls)、[内存保护](https://learn.microsoft.com/en-us/windows/win32/memory/memory-protection) |
| 用 cargo-bloat、cargo-llvm-lines 查代码膨胀 | 影响下载大小和代码页，几乎不算内存 | 无 | **再看**，安装包明显变大时 | [cargo-bloat](https://github.com/RazrFalcon/cargo-bloat)、[cargo-llvm-lines](https://github.com/dtolnay/cargo-llvm-lines)、[min-sized-rust](https://github.com/johnthagen/min-sized-rust) |
| Mac 着色器预先编译 | 启动时不现场编译 | 没找到内存实测 | **再看**，需装工具链并经用户点头 | [gpui](https://github.com/zed-industries/gpui) |
| 确认 GPUI 性能分析器没打开 | 打开后有两块 16 MB 上限的缓冲 | 上游修复前作者机器约 600 MB，改后约 21 MB | **已做到**。16 MB 大块不是它 | [Zed #45197](https://github.com/zed-industries/zed/pull/45197)、[profiler.rs](https://github.com/zed-industries/gpui/blob/b2d677057d67ae3c649e94a4115e660d85068bf9/crates/gpui/src/profiler.rs)、[journal.rs](https://github.com/zed-industries/gpui/blob/b2d677057d67ae3c649e94a4115e660d85068bf9/crates/gpui/src/profiler/journal.rs) |

## 怎么量

| 做法 | 为什么有用 | 实测数字（谁、什么条件） | 结论 | 来源 |
|---|---|---|---|---|
| 用正式构建在固定场景量：收起、闲置 10 分钟、开关设置窗几次 | 开发版读数会带偏优化方向 | 仓库小样（12-12 至 13，发布版，无真实业务，只当下限）：Mac 28 MB，Windows 63.5–63.8 MB，刚启动 82 MB | **做** | [WWDC22](https://developer.apple.com/videos/play/wwdc2022/10106/)、[footprint 手册](https://keith.github.io/xcode-man-pages/footprint.1.html) |
| Mac 用 footprint、vmmap、leaks、malloc_history，大块查调用栈 | 分类总账加归属 | 无 | **做** | [footprint 手册](https://keith.github.io/xcode-man-pages/footprint.1.html)、[WWDC22](https://developer.apple.com/videos/play/wwdc2022/10106/)、[Ghostty 文章](https://mitchellh.com/writing/ghostty-memory-leak-fix) |
| 分清「活着的」和「空着没还的」，静置至少 1 分钟再读 | 释放的页还会算几秒，且不保证回收 | 调研机实测：40 MB 释放后马上量 48.1 MB，5 秒后 7.1–7.2 MB；另一组一次停在 19.2 MB。别人在 26.5.1 上等 45 秒没回来 | **做** | [compose-rust #1388](https://github.com/DarkPyonix/compose-rust/issues/1388)、[velocity #36](https://github.com/mini-zoro/velocity/pull/36) |
| 显存分两类看：IOSurface 是窗口画面，IOAccelerator 是纹理和缓冲 | 改完画面后 unmapped 若上涨说明没放干净，看总数 | Rune 观察到释放的画面会挪到另一类继续计数 | **做** | [Metal 内存分析](https://developer.apple.com/documentation/xcode/analyzing-the-memory-usage-of-your-metal-app)、[降低占用](https://developer.apple.com/documentation/metal/reducing-the-memory-footprint-of-metal-apps)、[Chromium](https://chromium.googlesource.com/chromium/src.git/+/HEAD/docs/memory/graphics_metrics.md)、[Rune #161](https://github.com/anomalyco/rune/issues/161) |
| Windows 用 WPR 堆快照和 VMMap；目标按私有字节（主进程加插件进程）写明 | 工作集含共享页；清工作集后提交量不变（按定义推出） | 现有脚本量的是另一口径（私有工作集），不能混比 | **做** | [WPR](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/record-heap-snapshot)、[VMMap](https://learn.microsoft.com/en-us/sysinternals/downloads/vmmap)、[计数器](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex)、[工作集](https://learn.microsoft.com/en-us/windows/win32/memory/working-set)、[heaptrack](https://github.com/KDE/heaptrack)（Linux）、[samply](https://github.com/mstange/samply)（CPU 采样） |
| CI 出包后量整进程，先只记录不拦；局部用 dhat 断言 | 防止悄悄变大 | 没找到 GPUI 程序的现成案例；dhat 自称实验性；CI 机器的图形部分只能和自己历史比 | **做**第一层；局部断言等查清大块 | [dhat](https://docs.rs/dhat/latest/dhat/)、[CodSpeed](https://codspeed.io/docs/instruments/memory)、[footprint 手册](https://keith.github.io/xcode-man-pages/footprint.1.html) |
| 发版前长跑：开合、播放暂停各几百次后比对象个数 | 抓慢泄漏 | 见下节 boring.notch | **再看** | [boring.notch #1637](https://github.com/TheBoredTeam/boring.notch/issues/1637) |

## 真实案例

| 案例与做法 | 说明什么 | 实测数字（谁、什么条件） | 对 Fuyu Next | 来源 |
|---|---|---|---|---|
| 刘海应用 boring.notch：事件回调多持有引用、定时器没停 | 单次很小，开几天很大 | 用户实测：开 22 天 364 MB，约 99 MB 是漏掉的事件；另一例 157 → 73 MB（Debug 版只跑 11 分钟）。维护者开发版约 80 MB | **再看**。查到的配对释放正常，未逐个核对定时器 | [#1637](https://github.com/TheBoredTeam/boring.notch/issues/1637)、[#1260](https://github.com/TheBoredTeam/boring.notch/issues/1260) |
| GPUI 取词每次漏一点（输入法） | 量小但累积 | 上游作者 leaks：查一次词漏 3 个字符串，464 → 320 字节 | **再看**，随 GPUI 升级带上 | [gpui #959](https://github.com/zed-industries/gpui/pull/959) |
| Ghostty：大页复用没释放 | 给自己的内存打标签才好归因 | 有用户开 10 天涨到 37 GB | **再看**，以后自己管大缓冲时打标签 | [文章](https://mitchellh.com/writing/ghostty-memory-leak-fix) |
| Alacritty、Svix、jemalloc：闲置时内存不归还 | 不一定是泄漏 | Alacritty 开关约 1000 窗口后约 87 MB → 停在约 1 GB；Svix 无绝对数字 | **不做**换分配器 | [Alacritty #8769](https://github.com/alacritty/alacritty/issues/8769)、[Svix](https://svix.com/blog/heap-fragmentation-in-rust-applications)、[jemalloc #1398](https://github.com/jemalloc/jemalloc/issues/1398) |
| 闲置基线：GPU 画界面本来就有几十 MB 的底 | 目标合理，不必换界面框架 | GPUI 聊天样例约 88 MB，Tauri 142，Electron 150（单次对比，作者称不严谨）；Discord GPUI 早期内部版约 290 MB（两账号）；egui 135 → Slint 软件渲染 30 MB（Linux）；SwiftUI 56 → AppKit 13 MB；GPUI hello world 在 Windows 170 多 → 50 多 MB | **不做**换框架。Mac 180、Windows 200 MB 可行，做完再往下定 | [Better Stack](https://betterstack.com/community/guides/scaling-nodejs/gpui-rust-desktop-rendering/)、[InfoQ](https://infoq.com/news/2026/11/discord-rust-rewrite-gpui-zed)、[rproc](https://dev.to/trystan_sarrade/how-i-took-my-rust-gui-from-135-mb-to-30-mb-by-ditching-the-gpu-2i7d)、[AppKit](https://dev.to/woojinahn/a-13mb-cursor-monitor-appkit-undocumented-apis-zero-dependencies-1k72)、[Zed #10203](https://github.com/zed-industries/zed/issues/10203) |

## 不要做的

- **panic="abort"**：插件进程靠展开栈接住出错的插件调用，开了以后一个调用出错会带走整个插件进程。没找到它降常驻内存的实测。来源：[perf-book](https://nnethercote.github.io/perf-book/build-configuration.html)、[min-sized-rust](https://github.com/johnthagen/min-sized-rust)。
- **opt-level="s"/"z" 和 UPX 压缩**：界面绘制和插件解释执行吃 CPU；UPX 有被杀毒软件误报的情况，解压后代码页变成私有脏页，内存可能更高（推断，没实测）。来源：[min-sized-rust](https://github.com/johnthagen/min-sized-rust)、[WWDC22](https://developer.apple.com/videos/play/wwdc2022/10106/)。
- **换全局分配器**：内存上没有可指望的收益，Windows 上 mimalloc 还更费；换掉后 Mac 的查内存工具会看不到 Rust 的分配（推断）。
- **靠 malloc_zone_pressure_relief 还内存**：调研机实测（macOS 27.2.1）三次都返回 0，新分配器把它接到空函数上。macOS 15 没找到实测。来源：[libmalloc xzone](https://github.com/apple-oss-distributions/libmalloc/blob/main/src/xzone_malloc/xzone_malloc.c)、[compose-rust #1388](https://github.com/DarkPyonix/compose-rust/issues/1388)、[flashtex #1755](https://github.com/flash-tex/flashtex/pull/1755)。
- **用私有内核接口强制回收**：按参数个数猜调用约定，还出过端口引用泄漏。来源：[expo/exact #6453](https://github.com/expo/exact/pull/6453)。
- **Windows 靠清工作集让读数变小**：私有字节不变，用到时还要读回来。
- **Windows 交换链缓冲 3 减 2**：要改 GPUI 且所有窗口一起变，每窗口只省几 MB，还会让已知的掉帧更难查。来源：[DirectX 博客](https://devblogs.microsoft.com/directx/dxgi-flip-model/)。
- **换 wasmtime、换掉 GPUI、逐个调小线程栈、SQLite 开 mmap**：见上面各表。

## 来源没查到的

- lto、codegen-units、panic 对常驻内存的影响，只查到文件大小和编译时间。
- 画面缓冲张数 3 改 2 在桌面程序上省多少；一路没取到苹果该文档页正文。
- Windows 的 Trim 单独能省多少；毛玻璃、液态玻璃视图每窗口占多少。
- resvg/usvg、rayon 闲置线程、单个 HTTP 客户端各占多少；缩小解码 JPEG 库的内存实测。
- wasmi 2.0 与 wasmtime 的官方内存对比；2024 年后可靠的 Node 空载内存。
- 2024 年后 jemalloc、snmalloc 在 Mac 或 Windows 桌面程序的占用对比；Zed 公布的分配器对比表。
- Segment Heap 在 Rust 桌面程序上的前后数字，所以 Windows 这部分收益没有数字。
- Warp、1Password、TiKV 自己写的带前后数字的文章；Lapce 只有未结的用户报告；GPUI 常驻菜单栏程序的闲置数字。
- 16416 KB 那类大块归谁没对上；其他大块按尺寸推断归属，未用调用栈核实。
- MallocSpaceEfficient 的项目数字都是作者自测，样本小。
- 有一篇博客说 Windows 的 UMDH 当前版本不能用，只看到搜索摘要，没核实。
- 插件休息时是否一定关闭数据库连接，未核实。

查的日期：2026-12-30。
