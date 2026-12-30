# Fuyu Next 内存手册

开发时查的：看到什么现象先查哪里，哪类写法有现成的例子，已经改过什么。动手前的规矩在 `fuyu-next-memory` 技能，数字和量法在 [next-memory.md](../../investigations/performance/next-memory.md)，外面的资料在 [rust-memory-optimization.md](../../research/platform/rust-memory-optimization.md)。

## 按现象查

| 看到的 | 多半是 | 怎么确认 | 怎么改 |
|---|---|---|---|
| Mac 收起后一直 110 MB 上下，不回落 | 没变化也在重画，约 50 MB 显卡内存还不回去 | `sample <pid> 4`，静置时还有 `draw_with_drawable` | 找谁在定时 `cx.notify()`，先比再画 |
| Mac 收起时偶尔跳到 110 MB，几秒后回来 | 有变化重画了一次，正常 | 每 5 秒采一次，采一分钟 | 不用改 |
| Windows 上改完反而多十几 MB，等多久都不退 | 停画太早，驱动没把释放的东西放掉 | 给新旧两版补画同样多次，数就一样了 | 停之前多画一阵：`away.rs` 的 `SETTLING_LOOKS` |
| 开过设置窗口，关掉后降不回来 | 画布没还，或第三方库建了常驻的大表 | `vmmap <pid>` 看 `Display Drawable`；`heap <pid> -s` 数小块 | 藏起来时还画布；大表改成静态数据加下标 |
| Mac 上同一个操作做一次涨一截，`heap` 里却没有对应的活块 | 释放了的大块留在系统分配器里 | `vmmap <pid>` 看 `Malloc Large (empty)` | 1 MB 以上的 Rust 块已由 `heap/mac.rs` 直接还；系统库自己要的管不到 |
| 堆里有一两块十几 MB 的 | 整张图的像素 | 大小除以 4 再开方，看是不是哪个图的边长 | 按显示的形状和像素解，不看就放 |
| 打开某一页时冲高一下又回来 | 解图、模糊、整文件读入 | `phys_footprint_peak` 和当前值差多少 | 先缩后转、缓冲复用、流式 |
| 开着几天慢慢涨 | 键不断换新的表，或没有上限的队列 | `pnpm next:memory --watch 30` 看每小时斜率 | 写明谁来删，按总字节设上限 |
| 两次量差一倍 | 状态不一样：面板开着、欢迎页没点掉、刚关掉设置 | 截图看一眼 | 按技能「量」一节重来 |

## 现成的写法

| 要做的 | 照这里写 |
|---|---|
| 定时看一眼，没变化不画 | `src/fuyu/app/shell/ui/src/island/away.rs` 的 `Calm` |
| 静止后把多余画布还给系统（Mac） | `src/fuyu/app/shell/native/src/mac/order.rs` 的 `give_back_canvases`，岛在 `pace.rs`、设置窗口在 `fresh/frame.rs` 调 |
| 读一张图只要看得见的部分 | `src/fuyu/app/shell/native/src/wallpaper.rs` 的 `Fit` |
| 省内存的大半径模糊 | 同一个文件，先横后竖、中间用 u16 |
| 离开页面放掉图，回来不闪 | `src/fuyu/app/shell/settings/src/fresh/home/backdrop.rs` |
| 只读大表不进堆 | `src/fuyu/app/shell/settings/src/search/reading.rs` 的 `Readings` |
| 窗口关了按时销毁，预建的没人用也销毁 | `src/fuyu/app/shell/ui/src/popup/mod.rs` 的 `leave_later` |
| 队列按总字节设上限 | `src/fuyu/app/system/relay/src/state.rs` 的 `keep_report` |
| 内容写盘后内存只留编号 | `src/fuyu/app/system/input/src/clipboard/kept.rs` |
| 大文件边读边验、边解边写 | `src/fuyu/app/market/src/update/signed.rs`、`src/fuyu/app/market/src/package/entries.rs` 的 `pour` |
| 数据库闲下来还缓存 | `src/fuyu/app/system/data/src/db/connection.rs` 的 `rest` |

## 改过什么

想知道某处为什么这样写，`git show <提交>`，说明里有原因和要在真机上看的。

| 提交 | 改了什么 |
|---|---|
| `c711d80b83` | 岛没变化不重画，岛和设置窗口静止后还画布。Mac 上省得最多的一处 |
| `1093446a81` | Mac 上 1 MB 以上的块用完立刻还给系统，修反复开设置越攒越多 |
| `bb0771e87a`、`902adb741e` | 指针停在岛上、显示悬停小卡时也能静止 |
| `ab592f29e7` | Windows 上变化后再画 15 次才停；替换了 `fd8b5956d8` 那版每 10 秒画一次 |
| `068b2aed5f` | 壁纸和材质图按显示大小读，模糊的峰值 119 → 19 MB |
| `ed06b453c4` | 搜索拼音不再建常驻词典 |
| `49eb5fa31d` | 事件送达就丢，横幅、窗口、通知的登记随关随删 |
| `2e7823c4b0` | 插件大图先缩再转，共用一个下载器，空进程早收 |
| `2f9348bc01` | 没人接的消息按 8 MB 封顶，数据库闲时还缓存 |
| `f05d37cc08` | 截图、缩略图、阴影少拷一份 |
| `22d1d6efe1` | 剪贴板最近内容只留盘上那份 |
| `399185df71` | 托盘卡片没人点就销毁，日志运行中也换文件 |
| `e2d13f71b6` | 更新包和 Node 流式验签、解包 |
| `19645acef8`、`76e160606c` | 文字比较、长会话行、花费统计少留东西 |
| `c851acc37d` | 市场预览图只在停住时取，收起就放掉，盘上按 24 MB 封顶 |

## 这次学到的

1. **先量再改，量对状态。** 最先怀疑的是大块图片，实测占大头的是显卡内存，根子在一个定时重画。第一轮还把欢迎页展开着的数当成了闲置。
2. **两个系统都要量。** 同一处改动 Mac 少一半，Windows 多了 20 MB。只在一边量，就会把倒退发出去。
3. **开发版的数不能代替安装包。** 趋势一样，绝对值差十几 MB。
4. **数不对时做对照，不猜。** 新旧两版补画同样多次再比，几分钟就分清了是真变胖还是没放掉。
5. **审计要有人反驳。** 84 条里只有 47 条值得改，其余多是估算偏大，或者改了会闪、会丢东西。
6. **反复做同一件事再量。** 单次开关看不出攒内存，连做 5 次一目了然；还要停在真实会停的页面，之前几轮停在最省的一页，漏掉了最大的问题。
7. **堆优化多半不值钱。** Rust 自己的堆只有十几 MB，换分配器、抠结构体大小都不如少画一次、少开一个大窗口。

## 改了要跟着更新

量到新数改 `scripts/next/memory-baseline.json` 和 `next-memory.md`；踩到新现象在「按现象查」加一行；有了更好的例子就换掉「现成的写法」里的旧例子；提交后在「改过什么」加一行。
