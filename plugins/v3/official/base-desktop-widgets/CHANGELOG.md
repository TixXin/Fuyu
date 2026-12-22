# 更新记录 · Changelog

## 1.0.1

- 卡片套用的 iOS 风格预设会一直保留：增删组件、改设置、存取布局预设时不再退回普通的实底或液态玻璃。

- Cards keep the iOS style preset you picked: adding or removing widgets, changing settings, and saving or applying layout presets no longer turn it back into plain solid or liquid glass.

## 1.0.0

- 首个独立官方基座版本：通过 `fuyu.slotPoints` 定义 `desktop.widget/v1` 桌面卡片插槽点，基于 `desktop.canvas/v1` 与 `settings.kv/v1` 公开原语提供 `fuyu.desktop-widgets/v1` 服务、桌面组件设置页及跨分辨率相对比例布局预设，完整承接原有内置桌面组件布局与配置。

- First standalone official foundation release: defines the `desktop.widget/v1` desktop card slot point via `fuyu.slotPoints` and provides `fuyu.desktop-widgets/v1`, desktop widgets settings, and resolution-independent layout presets on top of `desktop.canvas/v1` and `settings.kv/v1`, seamlessly preserving existing user layouts and settings.
