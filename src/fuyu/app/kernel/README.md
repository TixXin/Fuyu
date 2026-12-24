# 插件内核

管插件的安装、启停、换新版、卸载，以及插件之间、插件和主程序之间的调用、状态和事件。它不认识任何一个具体插件，也不碰界面。真正跑插件的是 `app/sandbox`，界面由外壳画。规则的来由见 [插件平台](../../../../docs/architecture/rust-rewrite/features/platform.md)。

## 开起来

1. `Kernel::new(Options { … })`。`runner` 放 `Arc<Sandbox>`；`runtime` 给一个 tokio 多线程运行时的 `Handle`。之后内核的所有函数在哪个线程调都行，GPUI 主线程也行，那边直接 `await`。
2. 每组系统能力调一次 `kernel.system(…)`。
3. `kernel.start(Which::All)`。安全模式见[下面](#安全模式和找坏插件)。
4. 退出时 `kernel.close().await`，再 `sandbox.close()`。先后不能反，插件交出来的状态要先写完。

`tells` 收内核的消息（`News`），`listen` 收服务的状态和事件。这两个函数在后台线程上被叫到，里面只往自己的通道里放一句就返回，不做慢活，也不要在里面再调内核。

## 外壳用的

| 要做什么 | 用什么 |
|---|---|
| 有哪些插件、现在怎样 | `plugins()`、`status(id)`；变了会来 `News::Plugins`、`News::Status` |
| 画一页、一个横幅 | `render(id, surface, frame)`，回来的是节点的 JSON |
| 列表的几行 | `rows(id, surface, list, from, to)` |
| 收起条、横幅现在有什么 | `placed(point)`；变了会来 `News::Placed` |
| 用户点了什么 | `act(id, surface, act)`，不等结果 |
| 跑清单里的一条命令 | `command(id, command, input)` |
| 有哪些命令、各用什么快捷键 | `commands()`；变了会来 `News::Commands` |
| 用户改快捷键 | `set_key(id, command, 键)`；空串是关掉，`None` 是回到清单里的默认 |
| 两家抢同一个键，用户选了一家 | `prefer_key(id, command)` |
| 某一块开始显示、不显示了 | `visible(id, surface, 是否)`。显示着的插件不会因为闲着被收起来，所以关掉时一定要说一声 |
| 设置 | `settings(id)`、`set(id, key, 值)`；`None` 是回到默认 |

`commands()` 里 `holds_key` 是真的才去登记系统快捷键：同一个键只有一条是真，默认归先装的插件。`Ctrl+Alt+K` 和 `alt+ctrl+k` 算同一个键（`same_key`）。每次都拿整份去对，别只加不减。

`log(id)` 是这个插件最近的日志，`traces(id)` 是它动过什么。

`News::Changed` 是「该重画了」，`list` 有值时只是那个列表的行变了。插件崩了重开后，内核会替它的每一页发一次 `Changed`，外壳照常重画就行。

## 数据文件夹在哪

`home::Search { asked, beside, usual, app_data }.find()` 照这个顺序取第一个能用的：环境变量指定的（`asked`，要是绝对路径）；程序旁边有 `fuyu-portable.txt` 时用旁边的 `data`（试写不进就跳过，写在 `blocked` 里，要告诉用户）；`app_data` 里 `home.json` 指着的；平常的位置 `usual`；`app_data` 自己。**内部版本别把 `~/.fuyu` 传进来**，那是用户正在用的旧版的数据。

一个文件夹同时只给一台电脑用：

1. `home::taken(文件夹, 电脑名)`。`Free` 可以用；`By` 是另一台电脑正开着，告诉用户后退出；`Unclear` 是那台的时钟超前，或者锁读不出，叫 `watch_until_clear`，它最多看 3 分钟，回来是真才能用。它会一直占着线程，别放在界面线程上。
2. `home::hold(文件夹, 电脑名)`，留着它直到退出。它每分钟续一次，放掉时只删自己的锁。

`Source::AppData` 时不用查也不用锁。换位置还没写，第 2 批随设置窗口做。

## 主程序自己的设置

`Preferences::open(路径)` 开一个文件，按名字分成几块，各管各的：`get::<IslandSettings>("island")`、`set("island", &值)`。`set` 当场写完才返回，写不进回错误、内存里也不改；别人改了哪一块，`on_change` 会说。不认识的块原样留着。文件坏了用上一份好的，坏的那份另存；读不出（被占着、没权限）时只读，绝不拿默认值盖掉。它不依赖 `Kernel`，可以先开。

## 系统能力登记自己

```rust
kernel.system("data", move |plugin| owned.release(plugin), |ctx| {
    ctx.provide::<DbV1>(Arc::new(db))
        .state(DbV1::size(), |caller, param, out| Box::pin(async move { … }))
        .event(DbV1::changed(), |caller, param, out| Box::pin(async move { … }));
    ctx.close_files(move |plugin| files.close(plugin));
    Ok(())
})?;
```

- 第二个参数在插件**停用或卸载**时叫，把替它留着的东西全放掉。插件崩了重开、闲着被收起来时不叫。
- `close_files` 在给数据拍快照、还原、卸载之前叫：把这个插件开着的文件和数据库都关上，下次用再打开。开着文件的能力必须登记，不然换新版会失败。
- `state` 和 `event` 每种参数只跑一份，所有听的人共用；`own` 是每个插件各跑一份，`caller.plugin()` 就是它。第一个人来听才开始，最后一个人走了就取消。
- `state` 第一次就要发全部的当前值。

插件碰到这四样时，能力要记一笔，照下一节拦完，放行的再记：`kernel.trail().note(插件, Did::…, 名字)`。`OtherSecret` 是读了别人的密钥，`Program` 是起了程序，`OutsideFile` 是动了自己文件夹以外的文件，`Domain` 是连了哪个域名。只写名字，不写内容和密钥的值。插件自己用 `std::fs` 开的文件由插件进程报上来，不用能力管。

## 插件能碰什么

插件要碰的写在清单里：`hosts`、`local_network`、`folders`、`databases`、`open_schemes`。**没写的、用户没点头的都不许。**

- 第一次装上，清单里写的全部算点过头，所以装之前要把它们列给用户看。
- 换了新版，新版多要的先不给，旧的照用。多要的在 `Plugin.asks` 里，用户点头后叫 `kernel.allow(插件, 多要的)`。已经给了的在 `Plugin.allowed` 里。官方插件也一样。
- 收回叫 `kernel.forbid(插件, 要收回的)`。收回后插件会重启一次，正开着的连接、文件和监听跟着停，状态不丢。
- 能力问 `kernel.grants()`，每次用到都现问，不要存下来。`app/system/all` 已经接好，主程序不用自己传。
- 浮屿自己开的本机接口，一开就叫 `kernel.keeps_port(端口)`：准了 `local_network` 的插件也连不上这些端口。接口自己仍然要验令牌。
- `folders` 由插件进程拦，名单随 `Launch` 递过去。

## 规矩

- **谁来答**：几个插件提供同一个服务时，先装的那个答，用户可以换（`choose`）。它被关掉或卸掉后没有人自动顶上，除非这个服务写在 `Options::fallback` 里。
- **调用**：对方正在起来时最多等 5 秒；对方崩了，已经送过去的回 `peer-gone`，内核不重做。每个插件同时最多 64 个调用；互相调用最多套 16 层。
- **事件**：重启期间错过的，起来后补一次。让插件崩了的那条事件再给一次，又崩就不给了。
- **出错**：10 分钟里出错 3 次就关掉，原因存着，下次开浮屿也不会自己打开。和别的插件同在一个进程里、被别人连累的不算。
- **闲着**：10 分钟没事就收起来，有人调它、听的事件来了、它的页面显示了就再起来。
- **太频繁**：连着 5 分钟每秒被叫醒 10 次以上，就放慢到每秒一次，5 分钟后再看，插件列表里 `slowed` 是真。用户的操作和别的插件的调用照常马上送到；用户的操作不算次数。
- **存东西**：插件交出来的状态最多 1 MB，超了不存、报错，留着上一份；一个插件的设置合计最多 512 KB。更大的放自己的数据目录或 `db`。
- **换新版**：等手上的调用做完（用户点的最多等 10 秒，后台更新一直等），给数据拍快照，新版起来、每一页都画得出来才算数。哪一步不行都回到旧版和旧数据，断电也一样。

## 安全模式和找坏插件

主程序反复崩时一级一级收紧，由入口数次数、决定用哪一级：

| `Kernel::start` 的参数 | 开哪些 |
|---|---|
| `Which::All` | 全部 |
| `Which::Official` | 只开官方的 |
| `Which::OfficialBefore` | 只开官方的；3 天内更新过的先退回上一版，**数据也退到更新前那份**。退之前的数据另存着，`go_back_to` 能换回来。退了会来 `News::Trouble`，要告诉用户 |
| `Which::Nothing` | 一个都不开，只剩空岛和设置 |

被拦下的插件状态是 `Off { why: Paused }`，不写进名单，下次平常启动照旧开。用户在安全模式里点开某一个（`turn_on`），就开那一个。

二分排查：`begin_hunt()` 先把开着的全停掉，问用户「还坏吗」，`answer_hunt(还坏)` 每次停一半，33 个插件最多问 7 次。`NoPlugin` 是跟插件没关系；`Found(id)` 时那一个留着关，别的都开回来。`end_hunt()` 不找了。进度存着，中途重启也能接着问，`hunt()` 有值就是正在找。

## 复制诊断信息

`diagnostics(About { version, logs, touched })` 拼一段能直接贴给作者的文字，最长 16 KB：版本和系统、每个插件的状态、`logs` 里每份日志的最后 10 行、出了毛病的插件自己的日志。`touched` 是真才带上「插件动过什么」，默认别带，由用户勾。

密钥、邮箱、带用户名的路径都已换掉，规则是从旧版原样搬来的。别的地方要往外发一行文字，也先过 `redacted(行, 用户目录)`。插件的日志里仍可能有用户的原文，所以复制前先给用户看。

## 录下来重放

- 插件出过一次错，之后 10 分钟里起来的每一次都从头录：送进去的每一批消息，和它问系统要到的时间、随机数、文件内容。又出错就留下这一份，好好收场的当场删掉。每个插件留最近 3 份，`tapes(id)` 列出来。
- 开发插件时 `record(true)`，第一次出错就有得看。
- 一次最多录 32 MB，超了就不录这一次。里面有用户的原文（待办、剪贴板），只留在本机；要发给别人，先给用户看。
- 重放：`cargo run -p app-sandbox --bin app-sandbox-process -- replay <文件>`，或者 `app_sandbox::replay(路径)`。不碰真的文件，也不用开浮屿；最后两行是当时的错和重放出来的错，应当一样。要用原来那份 `.wasm`，换过新版就放不了了。

## 磁盘上

都在 `Options::home` 下面：

| 位置 | 是什么 |
|---|---|
| `roster.json`、`roster.last.json` | 装了哪些、开没开、谁来答哪个服务；后一个是上一份好的 |
| `keys.json` | 用户改过的快捷键，抢键时选了谁。读写规矩和 `roster.json` 一样 |
| `hunt.json` | 二分排查做到哪了 |
| `packages/<插件>/<版本>-<随机>/` | 解开的插件包 |
| `data/<插件>/` | 插件自己的数据目录 |
| `kept/<插件>/settings.json`、`state.json` | 设置，插件交出来的状态 |
| `snapshots/<插件>/<名字>/` | 换新版前的数据和设置，留最近 3 份和 14 天以内的 |
| `logs/<插件>.log` | 插件打印的话和内核说的它的事，满 128 KB 换一份，上一份叫 `.old.log` |
| `trail/<插件>.json` | 它动过什么，留 30 天。卸载后也留着，被撤销时靠它告诉用户该换哪几把密码 |
| `tapes/<插件>/*.tape` | 出错那几次的录像；`.run` 是正在录的 |
| `trash/` | 正在删的，下次启动时清掉 |

`<插件>` 是 `@作者/名字`，占两层目录。

## 还没有

Mac 上还没编过。
