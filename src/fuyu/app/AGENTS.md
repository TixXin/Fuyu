# src/fuyu/app/AGENTS.md

主程序。先读 [../AGENTS.md](../AGENTS.md)。这个工作区单独有锁文件，GPUI 只在这一份里。

## 引用只许往下

| 包 | 能引用（`sdk/` 之外） |
|---|---|
| `fuyu/`（入口） | 谁都行；没有包引用它 |
| `shell/*`、`market/`、`migrate/`、`sandbox/`、`system/all/` | `kernel/` 的接口 |
| `kernel/` | 没有，只引 `sdk/` |
| `shell/*` → `render/` → `kit/` | 画面单独一条链；`render` 在 `app/` 里只引 `kit`，`kit` 只认识 GPUI |
| `system/<组>/` | `sdk/system/` 和排在下面的组：`base` < `data`、`net`、`machine` < `desktop` < `input`、`integration`、`image`、`sound` < `capture` |

- 直接用系统能力的只有 `shell/native/`、`market/`、`migrate/`、`system/all/` 和入口。
- GPUI 只许 `kit/`、`render/`、`shell/ui/`、`shell/settings/` 和入口用。`shell/native/` 不碰，所以选文件的系统窗口放 `shell/ui/`。
- 颜色值和动效时长只写在 `kit/`。
- 源码里不出现插件名（`@fuyu/…`），只放行 `packaging/`、`migrate/`、`tests/`。

## 写法

- 界面线程不读文件、不联网、不等插件。
- `unsafe` 只许在 `win.rs`、`mac.rs`。
- 没有全局变量，状态放进能力自己的对象里。
- 谁开的归谁：插件停用，它起的程序、监听、快捷键、防睡眠、录屏一起收掉。
- 系统能力在后台线程跑，不依赖 GPUI；非主线程不可的事，由外壳递一个「到主线程去做」的入口进来。
- 能在任何系统上判断的逻辑写进 `shell/core/`，Windows 上就能测；`mac.rs` 只剩调系统接口。

## 加一项系统能力

先过三问：是系统接口或重计算吗、名字里没有业务词吗、别的插件用得上吗。有一个答不上来就放进插件。共用规矩（大块数据、订阅、错误码、取消和时限）在 `docs/architecture/rust-rewrite/system-capabilities.md`「所有能力共用的规矩」。先写 `sdk/system/<组>/` 的契约和假实现，再写这里。

## Mac

改了 `mac.rs`、`mac/`，Windows 上编不到：推上去后看 CI 的 `next-app-macos`，红了自己修。
