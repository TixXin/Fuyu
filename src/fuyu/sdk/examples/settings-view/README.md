# 在插件设置里预览标签

[Rust 插件](rust/src/lib.rs)和 [Node 插件](node/src/index.ts)做同一件事。在旧设置窗打开「插件」，选「标签预览」。两份示例一起安装时，可用插件 id 末尾的 `rust` 和 `node` 区分。

1. 在「标签」组的「文字」一栏改掉 `Fuyu`。这项由浮屿的普通表单校验和保存。
2. 在下方点「试用强调色」。插件改变自己的临时状态，再请求重画。点「恢复原色」就能撤销。两次点击都不会改写设置。
3. 切到另一页或关掉设置窗，再打开。文字沿用保存的值，颜色回到原色。

## 怎样接上

- [Rust 清单](rust/Cargo.toml)用 `[package.metadata.fuyu]`，`runtime = "rust"`。旧包省略这个字段也按 Rust 插件处理。[Node 清单](node/package.json)在 `fuyu` 里写 `"runtime": "node"`。
- 在 `points` 里声明一个 `settings.page/v2`，这里的 id 是 `sample`。只写接入点就会得到一个自绘块。要指定位置、观察项和回退文字，再声明一个 `settings_blocks` 块。它的 `view_id` 填接入点的 id。每个接入点至多配一个块。
- 这里的块叫 `swatch`，和文字设置共用 `labels` 分组。高度按逻辑像素填，可用范围是 80 到 360。调用 `view` 时能拿到实际宽高和深浅主题。
- 普通自绘块用 `view`。示例用 `preview`，并在 `watch` 列出 `caption`。插件从自己的设置里读已保存值。旧设置窗可以在本地把允许预览的文字填到同名的只读状态行。这个约定只作用于返回的界面树，不会把草稿发给插件。需要保存的字段仍写在 `settings` 里。
- 点击后先核对动作所属的 `surface` 仍然可见，再改临时状态并调用 `cx.redraw(surface)`。用这次动作带来的接入点，即使块显示在别的插件页面也一样。离开时在 `visible` 收到 `false` 后清掉临时状态。重画时不要主动索取键盘焦点。

## 在 Windows 离屏看效果

在仓库根目录用 PowerShell 7 和 Node 24 运行 `./src/fuyu/sdk/examples/settings-view/preview.ps1 --shoot _shots`。脚本把打开、点击、关页再打开的消息交给 Node 示例，用系统绘图库把回包画成中英文两张图。真实窗口的主题、布局、焦点和键盘操作要在主程序里核对。
