# 同一个窗口，打开两条 Dock

先试一套。[Rust 插件](rust/Cargo.toml)和 [Node 插件](node/package.json)各自成包，分别用 `@sample/dual-dock-rust` 和 `@sample/dual-dock-node`。每个包只声明一个贴边窗口 `bar`。甲是 `bar#a`，乙是 `bar#b`。两套同时试会有四条。

## 准备和打包

保留源码里的相对目录。用支持实例选屏的新版浮屿，打开灵动岛。进入本 README 所在目录。下文的 `fuyu` 指[开发命令行](../../cli/Cargo.toml#L10)，也可以把它换成 `cargo run --manifest-path ../../../Cargo.toml -p fuyu-command --`。

**Rust 插件**用 Rust 1.88 或更新版本。[入口](rust/src/lib.rs)在独立工作区里编成 wasm。

```sh
rustup target add wasm32-wasip1
fuyu plugin check rust
fuyu plugin build rust --out out/rust
fuyu plugin pack out/rust --out dual-dock-rust.fuyu
```

**Node 插件**用 Node 22.12 或更新版本和 npm。[入口](node/src/index.ts)从本地 `@fuyu-app/plugin` 导入开发包。

```sh
npm --prefix ./node install --ignore-scripts
fuyu plugin check node
fuyu plugin build node --out out/node
fuyu plugin pack out/node --out dual-dock-node.fuyu
```

每步成功后再继续。[命令格式](../../cli/src/plugin.rs#L9)里，`check` 对 Rust 源目录检查清单、文案等，编译要看 `build`。Node 的 `check` 会做类型检查和内存打包。`pack` 读构建目录里的 `plugin.toml`、资源和唯一入口（`plugin.wasm` 或 `plugin.mjs`）。输出文件要放在构建目录外，重打请换新文件名。

## 从打开到停用

1. 用新版浮屿打开自己打出的 `.fuyu` 文件。核对名称、类型和本地未审核提示，点「装上」。在设置的插件页确认已启用。只装包或启用不会打开 Dock。
2. 在托盘菜单选「双 Dock 控制页 · Rust」或「双 Dock 控制页 · Node」。点「打开甲乙」。初次两条都在主屏工作区底边居中，**会重叠**。看控制页上的两个编号。只有一屏时先点「关闭乙」看甲，再关甲、单开乙。找回按钮用原编号唤起已有实例。
3. 点「选屏」。把「默认屏幕」留在「跟随主屏」，给「乙的屏幕」选另一块屏幕的编号。等保存完成，只有乙应换屏。拖乙的上沿改变厚度，再换屏，甲不应动。窗口太薄点不到按钮时，用控制页关闭对应的一条。
4. 把乙改成「跟随主屏」，再把默认屏幕改成副屏编号。甲去副屏，乙留在主屏。回控制页点「乙跟随默认」，乙才跟到副屏。若旧表单还显示上一次的值，关掉设置窗再打开。
5. 让甲跟随主屏，乙单独指定外屏。拔掉外屏，乙应暂回主屏。接回后分别刷新两个下拉框。同一编号恢复就应回去，换了编号要重选。关乙后再改乙的设置，乙应保持关闭。点「打开乙」才读新值。
6. 点条上的「关闭甲」或「关闭乙」只关这一份。换屏保留各自拖好的厚度。关掉再开从清单的 64 逻辑像素开始。停用插件后，两条都应消失。重新启用后仍要手动打开。

## 看懂选屏和回执

- 点击「打开甲乙」时，[Rust](rust/src/lib.rs#L87) 调两次 `open_instance`，[Node](node/src/index.ts#L68) 调两次 `open_window`。两次都传 `window = "bar"`，实例短名分别是 `a`、`b`。两个请求各收自己的回执。一份失败，另一份仍能打开。条内点关闭时从点击来源取完整编号，交给 `close_window`。
- 两个 `select` 都用 `options_from = "screens"` 和 `sync = "local"`。每次查询读取 `screen/v1.displays`。选项值保留 `id` 原字符串，例如 Windows 的 `\\.\DISPLAY2` 或 Mac 的 `21`。编号后面的尺寸只供辨认。选中当前主屏的编号会固定这块屏幕，选 `primary` 则跟着系统主屏走。
- 宿主[先读实例键，再读共用键](../../../app/fuyu/src/plugins/popups/edge/preference.rs#L106)。甲只读 `screen`，乙先读没有默认值的 `b_screen`。点「乙跟随默认」时，Rust 用 `Patch::reset`，Node 用 `patchSettings({ b_screen: null })` 清除这一项。等宿主通知已保存的设置变化才更新。不会把空串或「继承」写成屏幕编号。
- 「请求已受理」只说明服务调用成功。条上的宽 × 高来自 `env.frame()` 或 `env.frame`，是这一份能画的逻辑尺寸。「最近左上角」来自 `window_changed` 的 `bounds.x/y`。位置没变可能没有新事件。最终落在哪块屏幕、是否居中，要看原生窗口。订阅中断后旧位置仅供参考。
- 打开过程中改了几次选屏，打开后只补一次更新。已打开时每次变更只给受影响的实例发 `update_window`，只指定完整 `id`。不发位置和大小，也不关窗重开。[宿主会重新读选择](../../../app/fuyu/src/plugins/popups/edge/update.rs#L36)。每份各自给请求编号，旧回执不能盖住新结果。没有定时查询。屏幕变化只保留在线编号供提示，不把屏幕列表、坐标或开关窗状态写进插件存档。
- 换屏失败时看对应卡片的提示和错误码。窗口还在就点「重试选屏」。`busy` 先等打开完成，`not-found` 要手动打开，`conflict` 要重读设置。旧主程序可能忽略选屏字段，即使调用成功也可能仍在主屏。

## 人工核验

下面是预期行为。次数只数示例发的窗口请求，两个包分别核对。每行从所写状态开始。

| 环境 | 操作 | 该看到什么 |
| --- | --- | --- |
| Windows 和 Mac | 两份都关着，点「打开甲乙」。再单独找回乙。 | 首次打开甲、乙各 1 次。找回只打开乙 1 次，编号不变。 |
| Windows 混合缩放 | 主屏 100%，左侧外屏 150%。甲乙都开着，只把乙改到左屏。 | 仅更新乙 1 次。左上角 x 应为负，单位是物理像素。乙在左屏工作区底边居中，不压任务栏。可用宽度够时条上仍显示 352，不把 150% 再乘一次。 |
| Mac 更换主屏 | 默认选 `primary`，乙固定当前主屏的编号。把系统主屏改成另一块。 | 甲跟着主屏，乙仍在原屏。左上角按点看，换原点后坐标可能变。对照菜单栏和系统 Dock 之外的工作区。插件主动更新 0 次。 |
| 两屏，乙已选 `primary` | 改默认屏幕，再清掉乙的覆盖，再改一次默认屏幕。 | 先只更新甲 1 次，再只更新乙 1 次，最后甲乙各 1 次。全程不开关窗。 |
| 连续改乙 | 乙还在打开时连改两次。等它打开后，再连续保存两个不同的新值。 | 打开时的两次变化合成 1 次更新。之后若收到两次变更通知，乙再更新 2 次。甲始终 0 次。即便旧请求晚报 `cancelled`，也只看最后一次的结果。 |
| 仅一屏或外屏离线 | 从控制页关乙，改乙的屏幕，再改默认屏幕。 | 关闭乙 1 次。乙收到 0 次更新、0 次打开。默认值确实变了才更新甲 1 次。 |
