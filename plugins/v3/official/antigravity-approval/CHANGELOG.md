# 更新记录 · Changelog

## 0.2.0

- 分两档：「不拦命令」（开了 TURBO 选这个，新装默认）和「严格」（在岛上审批会改东西的命令）。0.1.0 里开着审批的配置升级后是「严格」，行为不变。Antigravity 提问时的「等你」提醒由浮屿主程序负责（issue #1880、#1939）。
- 可以自己填放行的命令开头，一行一个；命令拆段后每一段都命中才放行。
- 只读命令多认了一批常见查询：`gh … list / view / status`、`npm ls / view`、`pnpm why`、`docker ps / images`、`cargo tree`、`kubectl get`、`<命令> --version` 等。
- 说明写清「照 agy CLI 的权限设置」只对 agy CLI 的会话生效，桌面 App 和 IDE 不读。

- Two modes: "Don't stop commands" (pick it with TURBO; the default for new installs) and "Strict" (approve commands that change things on the island). A 0.1.0 setup with approvals on becomes Strict, so nothing changes. Fuyu itself shows Antigravity's questions as waiting on the island (issues #1880, #1939).
- Add your own allowed command starts, one per line; a command passes only when every part of it is covered.
- More common queries count as read-only: `gh … list / view / status`, `npm ls / view`, `pnpm why`, `docker ps / images`, `cargo tree`, `kubectl get`, `<command> --version` and others.
- The hint now says "Follow the agy CLI permissions" applies to agy CLI sessions only; the desktop App and the IDE don't read them.

## 0.1.0

- 第一版（实验）：Antigravity 跑 `run_command` 前在岛上弹审批卡片，可以允许、拒绝或交回；只读命令和 `agy` CLI 自己已有规则的命令不打扰；浮屿没开、超时或出错时一律交给 Antigravity 自己处理。

- First version (experimental): before Antigravity runs `run_command`, a card on the island lets you allow, deny or hand it back; read-only commands and commands the `agy` CLI already has rules for pass quietly; if Fuyu is off, times out or fails, Antigravity decides on its own.
