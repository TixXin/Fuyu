# 桌面组件 · Desktop widgets

`@fuyu/base-desktop-widgets` · 浮屿官方基座插件 · Windows / macOS

把浮屿与插件小组件固定在桌面壁纸上方、普通窗口下方，回到桌面即可一眼查看，支持多屏布局、材质外观与跨分辨率相对比例布局预设。

## 装好后在哪里

- **桌面壁纸层画布**：在桌面壁纸之上、普通应用窗口之下展示小组件卡片；空白区域点击穿透，不抢占键盘输入焦点；被全屏或最大化窗口遮挡时自动休眠省电。
- **设置 → 通用 → 桌面上显示什么**：一键开启或关闭桌面组件桌面层。
- **设置 → 外观 → 桌面组件 / 设置 → 插件 → 桌面组件**：选择目标显示器、卡片不透明度、位置锁定、组件开关，以及按相对锚点与比例保存/套用的布局预设。
- **开放桌面组件基座接口**：通过 `fuyu.slotPoints` 定义 `desktop.widget/v1` 插槽点，并提供 `fuyu.desktop-widgets/v1` 服务供官方与社区插件查询、放置、更新和移除自己的桌面卡片实例。

## 怎么用

1. 在「设置 → 通用 → 桌面上显示什么」或「设置 → 外观 → 桌面组件」打开「在桌面上显示组件」。
2. 勾选想要展示在桌面的组件卡片（如今天的待办、下一个会议、月历、天气、计时器、系统监控，或任何提供桌面尺寸的已安装插件）。
3. 在桌面上拖动卡片顶栏调整位置（自动吸附 16px 网格并防重叠），点击外观按钮切换经典、液态玻璃、背景图或无框透明材质，以及调整组件自定义配置项。
4. 排好满意的桌面布局后，可在设置里保存为**布局预设**（按相对锚点与屏幕比例记录，切换不同分辨率显示器也能自适应套用）。

## 权限说明

作为桌面画布的官方基座插件，本插件不调用内部私有桥接，仅通过公开 L0 原语服务工作并显式声明以下权限：

- `desktop:layout`：管理全局桌面组件实例列表、跨插件卡片防重叠排布、授权状态同步与相对比例布局预设（普通仅操作自身卡片的插件无需申请此权限）。
- `settings:desktop-widgets`：通过 `settings.kv/v1` 读取与版本化 CAS 写入 `fuyu-desktop-widgets` 布局设置，保证老用户升级与多端并发写入零数据丢失。
- `desktop:media`：支持用户为桌面卡片背景选择本地单图或轮播文件夹并管理授权。
- `system:read`：读取连接的显示器工作区尺寸、缩放比例与主副屏标识，用于多屏归属与拔屏回退。

插件全程离线运行，不发起任何网络请求，所有布局与预设仅保存在本机。

---

## English

`@fuyu/base-desktop-widgets` · Official Fuyu foundation plugin · Windows / macOS

Pin Fuyu and plugin widget cards directly above your desktop wallpaper and below normal windows, with multi-display placement, card materials, and resolution-independent layout presets.

### Where it shows up

- **Desktop wallpaper canvas**: renders widget cards above the wallpaper and below application windows; blank desktop areas stay click-through without stealing focus, and covered canvases automatically suspend to save power.
- **Settings → General → What's on your desktop**: toggle the desktop widgets layer on or off.
- **Settings → Appearance → Desktop widgets / Settings → Plugins → Desktop widgets**: configure target display, card opacity, position lock, active widgets, and relative-proportion layout presets.
- **Open foundation interfaces**: declares the `desktop.widget/v1` slot point via `fuyu.slotPoints` and provides `fuyu.desktop-widgets/v1` so official and community plugins can list, place, update, and remove their own desktop cards.

### Permissions

As the official desktop canvas foundation plugin, this package uses zero private kernel bridges and relies exclusively on public L0 primitive services with explicit permissions:

- `desktop:layout`: manages the global desktop widget layout, collision-free placement, widget ownership sync, and relative-coordinate layout presets (regular plugins managing only their own cards do not need this permission).
- `settings:desktop-widgets`: reads and CAS-updates `fuyu-desktop-widgets` via `settings.kv/v1` so existing user layouts migrate and update without data loss.
- `desktop:media`: lets users pick local image files or folders for custom card backdrops.
- `system:read`: reads connected display work areas, scale factors, and primary display flags for multi-monitor placement.

Runs 100% offline with zero network requests.

---

## 给开发者 · For developers

- 注入服务：`desktop.canvas/v1`、`settings.kv/v1`（必需），`clients`、`commands`、`locale`、`settings`（可选）
- 对外提供服务：`fuyu.desktop-widgets/v1`（`status`、`list`、`add`、`update`、`remove` 及实例变更事件）
- 定义插槽点：`desktop.widget/v1`（`surface: "desktop"`，`perPlugin: 8`）
- 使用插槽：`settings.section/v1`
- 命令：`toggle-enabled`、`toggle-locked`
- 还没上架：`package.json` 带 `"private": true`，`pnpm plugin:publish-official` 会跳过它，等任务 E125.16 摘掉再上架。
- 本地调试：内置 `desktop-widgets` 还在当家时（迁移阶段 1，或没有验签通过的市场安装），宿主不会加载 `source: dev` 的这个包，开发日志里会写明「被内置 desktop-widgets 按住」。要看接管效果，用本地市场装签名包，或在测试里给 `startHost` 传 `migrationSpecs`。迁移规矩见 `docs/architecture/micro-shell-plan.md` 2.5。
- Not listed yet: `package.json` carries `"private": true`, so `pnpm plugin:publish-official` skips it until task E125.16 removes the flag.
- Local development: while the built-in `desktop-widgets` still owns the feature (migration stage 1, or no verified market install), the host does not load a `source: dev` build of this package and says so in the development log. To try a takeover, install a signed package from a local market, or pass `migrationSpecs` to `startHost` in a test.
