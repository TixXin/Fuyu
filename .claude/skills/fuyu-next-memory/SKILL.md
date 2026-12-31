---
name: fuyu-next-memory
description: ALWAYS invoke BEFORE adding something to the pure-Rust Fuyu Next (src/fuyu/) that stays resident or holds pixels - a new GPUI window or one hidden instead of removed, a poll loop or timer that calls cx.notify, a decoded image or blurred backdrop, a cache or map keyed by ids, an unbounded channel, a tokio runtime, a long-lived thread - including a small change to when a window is redrawn, hidden or closed. Also ALWAYS invoke BEFORE measuring or explaining Fuyu Next memory. Do NOT judge a Fuyu Next memory number without loading this skill first. Do NOT invoke for the Tauri version in src/desktop/ (fuyu-memory). 触发：新版内存、Rust 版吃内存、Fuyu Next 占用多少正常、量一下新版内存、新版内存涨、收起了还占这么多、设置窗关了内存不降、加个窗口、加个轮询、加张图、缓存、泄漏、IOSurface、显存。
---

# 让 Fuyu Next 少占内存

做完的标准：收起静置时不再重画；看不见的窗口和图片真的放掉；改前改后用同一种状态量过，`pnpm next:memory --compare` 不变红。最常漏的是「没变化也 `cx.notify()`」：它不涨堆，却让几十 MB 显卡内存一直还不回去。

这里只排做法和坑，细节按下表查，不用整份读：

| 要查什么 | 去哪 |
|---|---|
| 看到某个现象，多半是什么原因 | `docs/architecture/rust-rewrite/memory.md`「按现象查」 |
| 某种写法有没有现成的例子 | 同一份「现成的写法」 |
| 某处为什么这样写，是哪个提交 | 同一份「改过什么」 |
| 现在占多少、新旧对比、怎么量出来的 | `docs/investigations/performance/next-memory.md` |
| 看过但决定不改的、还没做的 | 同一份「看过、决定不改的」「还能做、要先定的」 |
| 别的程序和库怎么做，某个办法值不值得试 | `docs/research/platform/rust-memory-optimization.md`，按主题分节 |
| 基线 | `scripts/next/memory-baseline.json` |

## 内存在哪

Rust 自己的堆只占一小块（Mac 约 15 MB）。大头是画面：

- **窗口画布**：宽×高×4 字节×最多 3 张，只看窗口多大，和画了什么无关，透明的地方一样算。岛的窗口收起时也是 1200×760 点，2 倍屏一张 14.2 MB。
- **Metal 底数约 50 MB**：进程只要还在画就占着，停画几秒系统才收走。所以「不画」比任何堆优化都值钱。每多一个窗口另加约 5 MB。
- **图片**：解开后宽×高×4，内存一份、显存再一份，和文件多大无关。
- **插件进程**：每个插件约 1–2 MB，不装插件时约 2–3 MB。

## 重画

- 定时去看一眼的代码，**看完没变就不许 `cx.notify()`**。岛照 `src/fuyu/app/shell/ui/src/island/away.rs` 的 `Calm`：把会影响画面的几项拼成一个值，和上次相等就不画。加了新的、会被轮询改到的画面状态，要一起加进 `Calm`，不然它变了岛不动。
- **Windows 上停画之前要再画一阵**：驱动要等后面几次画面才放掉已释放的显存和内存，一停就挂着，等多久都不退。`away.rs` 的 `SETTLING_LOOKS` 管这个；关窗口、放图片之后别马上停。Mac 相反，越早停越好。
- 时间到了要变的画面自己定闹钟（kit 的 `live.rs` 的 `wake_in`、岛的 `wake.rs` 的 `schedule`），不能指望别人的轮询顺带重画一次。
- 静止 2 秒后岛把多余的画布还给系统（`Panel::give_back_canvases`）：把 `drawableSize` 改成 1×1 再立刻改回来。不清 `layer.contents`，清了窗口会白一下。

## 窗口

- 用到才建，藏起来后按 `keep` 计时 `remove_window`；只 `orderOut` / `hide` 画布不会还。开机预建的窗口没人打开也要到点销毁。
- 开多大看内容要多大，不要给一个「够用」的大透明窗。
- 关掉之后还活着的多半是强引用：任务和回调里用 `WeakEntity`，任务存进字段、别 `.detach()` 一个不会结束的。

## 图片

- 按要显示的物理像素解，方图先按显示形状裁再缩（`src/fuyu/app/shell/native/src/wallpaper.rs` 的 `Fit`）。模糊过的图没有细节，存小图显示时放大。
- 先缩小、再转正、再转 RGBA；反过来峰值多一倍。大缓冲用完就 `drop`，不要 `to_vec()` 一份再处理。
- 自己拿着的 `Arc<RenderImage>` 换掉或不看时要 `cx.drop_image`，只丢 `Arc` 显存那份还在。
- `AnyElement` 只在 `render`、`paint` 里造：绘制之外造的进了一块没人清的内存，连里面抓着的 `Entity` 一起留到退出。

## 表、通道、线程

- 键会不断换新的表（通知 id、文件路径、会话 id）必须写明谁来删；带正文的队列按总字节设上限，不只按条数。`node scripts/check/check-next-memory.mjs` 会拦无界通道、按核数开线程的 runtime、进程级会长大的缓存；确实没问题的进它的白名单并写理由。
- 比较、校验、复制大文件用流式（64–256 KB 一块），不要两份都读进内存。
- 只读的大表用编进程序的静态数据加下标，不要开机搬进堆：第三方库常在第一次调用时偷偷建一份，进程不退就不放。
- Mac 的后台线程和读图函数外面包 `autoreleasepool`。

## 量

1. 状态写清楚：岛收起、设置窗没开过，静置满 15 秒再读。面板开着、欢迎页没点掉、刚关掉设置窗，都不是闲置，数能差一倍。
2. `pnpm next:memory` 只读地量正在跑的那份（连量 5 次取最高，Mac 上显存会来回跳 50 MB，单看一次不算数）；`--state collapsed|settings|after-settings` 写状态，`--compare` 和基线比，`--watch <分钟>` 查慢涨，`--host <ssh 名>` 量 Windows，`--heap` 看堆里的空洞。数都是主进程加插件进程，Windows 的显存另记。
3. 两个系统都量正式包，一边变好另一边可能变差。新旧两版同样步骤交替跑两轮；数对不上时给两边补画同样多次再比，能分清是真变胖还是没放掉。
4. 临时起一份来量，用 `FUYU_NEXT_HOME` 指到空目录，量完用 `kill -9` 把它和 `--plugins` 子进程一起关掉再查一遍：普通 `kill` 会被当成崩溃，自己又拉起来。
5. 找大块是谁的：带 `MallocStackLogging=1` 启动，`malloc_history <pid> -allBySize`；画布看 `vmmap <pid>` 里的 `Display Drawable`，后面写着像素尺寸。单块大小除以 4 开方，多半就是哪张图。

## 不做的事

- 换 mimalloc / jemalloc：两边都试过或有实测，提交量更大，Mac 上还会让 `heap`、`malloc_history` 失灵。
- `malloc_zone_pressure_relief`：新 macOS 上返回 0，一点不还。
- `panic = "abort"`：插件进程靠展开栈接住出错的插件。
- 换 wasmtime、插件共用一个 Engine：前者占得更多，后者停掉的插件代码收不回来。
- 定时清工作集：只是数字好看，一碰就回来。

## 收尾时更新

- 降了或因为新功能必须涨：同一状态重量，`pnpm next:memory --save` 改基线，提交说明写清为什么涨。
- 提交后在 `docs/architecture/rust-rewrite/memory.md` 照「改了要跟着更新」补一行。
- 踩到这里没写的坑：程序能判断的加进 `scripts/check/check-next-memory.mjs`，判断不了的才在上面加一条带原因的；数字和经过写进 `next-memory.md`。
- 规则已经被检查接管，或代码改得不成立了，就删掉那一条。
