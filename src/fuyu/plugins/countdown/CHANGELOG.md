# 更新记录 · Changelog

## 0.1.0

- 纯 Rust 重写倒数日和纪念日插件（`@fuyu/countdown`），合入原日常组件的倒数日卡片。
- 数据存入 SQLite（`db/v1`），背景图经 `image/v1` 存入插件数据目录，提醒改为 `timer/v1` 到点单并支持自定义提醒时间（默认 09:00）。
- 支持公历与农历（含闰月）、不重复 / 每年 / 每月（含月末回落）/ 每周重复、月历视图、删除撤销，以及从旧版 `countdown.json` 与 `fuyu-daily-widgets` 分批迁移。
