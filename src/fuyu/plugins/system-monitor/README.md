# 系统监控 · System monitor

`@fuyu/system-monitor` · 纯 Rust 版浮屿官方插件 · Windows / macOS

在悬浮岛页面、收起条和组件卡片上看处理器、显卡、内存、网速、系统盘、电池和最占资源的程序；读数偏高（或电量、磁盘可用空间偏低）时变色提醒。

- **合并范围**：原官方插件 `@fuyu/system-monitor` 与原内置 `system-widgets` 中的「系统状态」「实时网速」组件及最占内存程序列表（按方案不带「释放内存」，不结束任何进程，也不由插件启动外部系统命令）。
- **接入点**：岛内页 `main`、收起条 `bar`、组件 `system-status` 与 `network`，设置由清单 `settings` 声明。
