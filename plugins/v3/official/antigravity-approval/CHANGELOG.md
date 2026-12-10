# 更新记录 · Changelog

## 0.1.0

- 第一版（实验）：Antigravity 跑 `run_command` 前在岛上弹审批卡片，可以允许、拒绝或交回；只读命令和 `agy` CLI 自己已有规则的命令不打扰；浮屿没开、超时或出错时一律交给 Antigravity 自己处理。

- First version (experimental): before Antigravity runs `run_command`, a card on the island lets you allow, deny or hand it back; read-only commands and commands the `agy` CLI already has rules for pass quietly; if Fuyu is off, times out or fails, Antigravity decides on its own.
