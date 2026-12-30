# 两张选城市卡，各自只认最后一次选择

当前是上海。先点「杭州 8 秒」，马上点「苏州 2 秒」。两次点击都看到了同一份上海、同一个修订号。等杭州和苏州的回复都到了，**这张卡最多只发一条改成苏州的请求**。苏州失败就两条都不发。另一张卡继续等自己的结果。

[计量卡](../widget-redraw/README.md#L19)讲了修订冲突。这里多了一步。两个请求都带同一修订时，主程序单看修订，分不出用户最后点的是哪一个。示例在发请求前自己做选择。这个规则只管还没发出的请求，只在本插件内生效。

## 先装一套，放两份

两个包各自只声明一次 `widget/v2`，组件 id 都是 `city`。试双卡时选**同一包的同一组件两次**。换另一套时再照做。保留仓库里的相对路径，在本 README 所在目录使用新版 [`fuyu` 命令行](../../cli/src/plugin.rs#L6)。还没安装命令行时，可按[开发指南](../../GUIDE.md#L21)把下面的 `fuyu` 换成 `cargo run --manifest-path ../../../Cargo.toml -p fuyu-command --`。

**Rust 插件**用 [Rust 1.88 或更新版本](../../GUIDE.md#L14)。[独立清单](rust/Cargo.toml#L8)按路径引用开发包，[入口](rust/src/lib.rs)编成 `plugin.wasm`。

```sh
rustup target add wasm32-wasip1
fuyu plugin check rust
fuyu plugin build rust --out out/rust
fuyu plugin pack out/rust --out widget-latest-rust.fuyu
```

**Node 插件**用 [Node 22.12 或更新版本](../../node/GUIDE.md#L1148)和 npm。[清单](node/package.json#L5)引用本地 `@fuyu-app/plugin`，[入口](node/src/index.ts)打成 `plugin.mjs`。

```sh
npm --prefix ./node install --ignore-scripts
fuyu plugin check node
fuyu plugin build node --out out/node
fuyu plugin pack out/node --out widget-latest-node.fuyu
```

每步成功再做下一步。用新版浮屿打开自己打出的 `.fuyu` 文件，核对本地包并启用。Rust 选「选城市 · Rust」，Node 选「选城市 · Node」。

- 首页用[「调整布局」和「添加组件」](../../../app/shell/ui/src/board/words.rs#L5)，选完点「完成」。要看拿掉再恢复，在同一次布局调整里用「拿掉」和[「撤回」](../../../app/shell/ui/src/board/acts.rs#L68)。
- 桌面在设置的[「桌面组件」](../../../app/shell/settings/src/desktop.rs#L86)打开「在桌面上显示组件」并选中组件。要摆第二份，右键卡片选[「添加组件」](../../../app/shell/ui/src/desktop/words.rs#L8)。点按钮前关掉这张卡的点穿。
- 第一行显示当前城市和完整实例号。没写 `city` 时默认显示上海，不主动写配置。第二行平时显示修订。两次点击之间不用等新帧。试跨位置时让首页和桌面都保持可见。

## 看一笔请求

1. 按钮带着当前实例、修订和目标城市。收到点击时，[Rust](rust/src/lib.rs#L117) 和 [Node](node/src/index.ts#L49) 先核对组件、可见性、实例和最近一帧的修订。过期的点击只要求重画来源卡，不顶掉有效选择。
2. 每张卡用完整实例号做键。每次受理点击都新建一个请求对象，换掉这张卡的上一个。只调 [`timer/v1.wait`](../../system/base/src/timer.rs#L261) 模拟耗时。杭州等 8000 毫秒，苏州等 2000 毫秒。两次等待可以重叠。没有网络请求、周期刷新或取消旧等待的调用。
3. 等待结束后，[Rust](rust/src/lib.rs#L151) 用 `Arc::ptr_eq` 比较两个引用，[Node](node/src/index.ts#L84) 用 `latest.request !== request` 排除旧对象。只有同一个请求仍在等待、原卡仍可见、等待成功，才把状态改成「已发请求」并用原修订发一次 `city` 补丁。失败或取消只结束这一笔。旧回复只归还自己的等待名额。
4. [主程序](../../../app/fuyu/src/plugins/widget.rs#L85) 收到请求后核对归属、实例和[修订](../../../app/fuyu/src/plugins/widget.rs#L12)。「等待中」和「已发请求」都不改第一行。只有新帧的 `config.city` 才能改变当前城市。看到新值也只说明这一帧用了它。配置请求没有写盘回执。插件不猜下一版，不提示保存成功，不自动重试。

**两端怎么传值。** Rust 修订用 `u64`。`Finished` 标了 `#[serde(skip)]`，只由 [`cx.run`](../../plugin/src/cx.rs#L123) 把原来的 `Arc` 带回。Node 的[按钮动作](../../node/view.mjs#L7)只收[可存储的值](../../node/service.d.ts#L5)，所以按钮上的修订是十进制字符串。比如 `9007199254740993n` 写成 `"9007199254740993"`。核对通过后直接取帧里的 `bigint`。[等待毫秒数](../../node/generated/system.d.ts#L14)和[配置请求的修订](../../node/widgets.mjs#L19)也都用 `bigint`，不转 `number`。`cx.run` 成功和失败都把同一对象交给[内部动作](../../node/runtime.mjs#L156)，[处理时](../../node/runtime.mjs#L363)不再经过按钮序列化。

**为什么不会把两张卡都刷一遍。** 两端在 `act` 末尾对 `city` 声明调用 `redraw`。点击时 SDK 补上当前实例。异步动作没有当前实例，这一行只关掉默认全刷，不产生重画消息。有效回复另用完整实例重画一次，让这张卡能显示请求状态。旧回复不重画。见 [Rust 的目标选择](../../plugin/src/cx.rs#L326) 和 [Node 的目标选择](../../node/widgets.mjs#L90)。

**拿掉、暂藏和恢复。** [可见性通知](../../../app/fuyu/src/plugins/faces.rs#L189)只说明这张卡是否显示。暂藏也可能收到 `visible(false)`。示例宁可丢掉这次选择，收到就清掉这张卡的请求身份，重新显示要重新点。不会改系统撤回规则。即使没有收到隐藏通知，只要快回复处理过，慢回复也没有机会补发。若中间没观察到移除，同号、同修订、同值的卡又出现，公开接口无法证明它是否一直是原来那张。此时仍有效或已在路上的请求可能被采纳。

**内存上限。** 每个插件运行实例最多记 32 张卡，每张最多 8 笔还没回来的等待。第 9 次有效点击也会使前 8 笔失效，但只提示忙，不再开等待。表满时不挤掉其他卡。隐藏后表里只保留未结束的等待计数，归零就移除空记录。停止时清空。Rust 用 [`#[serde(skip)]`](rust/src/lib.rs#L69)，Node 用 [`WeakMap`](node/src/index.ts#L20)，这些记录都不进插件存档。

## 单卡顺序

以下都是读源码得到的预期，Rust 和 Node 各走一遍。每行独立，从可见的首页甲 `1`、上海、修订 7 开始。实际编号、修订按帧取。`杭①` 表示第一笔选杭州，`苏②` 表示第二笔选苏州。序号只方便跟读。各步按箭头对齐，`0` 表示这一步没有配置消息。只数配置，不数等待和重画。

两端传的都是 [`widget.update`](../../api/src/message.rs#L259)。下表列出各自内存里的字段。Node 的 `7n` 由 [SDK 编码](../../node/codec.mjs#L38)成整数，发给主程序时不带 `n`。

| 简写 | Rust 发出的 `WidgetUpdate` | Node 发出的 `widget.update` 内容 |
| --- | --- | --- |
| 甲苏 | `instance="1", expected_revision=7, patch={"city":"suzhou"}` | `{instance:"1", expected_revision:7n, patch:{city:"suzhou"}}` |
| 甲杭 | `instance="1", expected_revision=7, patch={"city":"hangzhou"}` | `{instance:"1", expected_revision:7n, patch:{city:"hangzhou"}}` |
| 乙苏 | `instance="desktop/1", expected_revision=7, patch={"city":"suzhou"}` | `{instance:"desktop/1", expected_revision:7n, patch:{city:"suzhou"}}` |
| 乙杭 | `instance="desktop/1", expected_revision=7, patch={"city":"hangzhou"}` | `{instance:"desktop/1", expected_revision:7n, patch:{city:"hangzhou"}}` |

| 情形 | 先后顺序 | 两端每步发什么 | 最后能判断什么 |
| --- | --- | --- | --- |
| 快先到 | 点杭① → 立即点苏② → 苏②成功 → 杭①成功 | 0 → 0 → 甲苏 → 0 | 未见新帧仍显示上海。若收到苏州、修订 8 的帧，才显示苏州。 |
| 慢先到 | 点杭① → 约 7 秒后仍在等时点苏② → 杭①成功 → 苏②成功 | 0 → 0 → 0 → 甲苏 | 杭州先到也要丢弃。苏州是否生效看新帧。 |
| 旧等待失败或取消 | 点杭① → 点苏② → 杭①报错 → 苏②成功 | 0 → 0 → 0 → 甲苏 | 苏②照常等，主程序仍可能拒收。 |
| 新等待失败或取消 | 点杭① → 点苏② → 苏②报错 → 杭①成功 | 0 → 0 → 0 → 0 | 保留本帧上海，提示失败或取消。不补发杭州。 |
| 同名重发 | 点杭① → 点杭② → 杭①成功 → 杭②成功 | 0 → 0 → 0 → 甲杭 | 只有第二次能发。若把两个回复顺序对调，消息是 0 → 0 → 甲杭 → 0。 |
| 杭 → 苏 → 杭 | 连点杭① → 苏② → 杭③ → 苏②成功 → 杭①成功 → 杭③成功 | 0 → 0 → 0 → 0 → 0 → 甲杭 | 第一次和第三次同城、同修订，仍是两次选择。 |
| 点旧按钮 | 收到修订 8 的帧 → 点修订 7 的苏州按钮 | 0 → 0 | 不启动等待，仍按修订 8 的帧显示。 |
| 主程序拒收旧修订 | 点苏① → 主程序已改到修订 8 → 苏①成功 | 0 → 0 → 甲苏 | 插件仍发 7。主程序处理时若仍为 8 就忽略。最终城市看修订 8 或后续帧。 |
| 快到时缺席，已通知隐藏 | 点杭① → 点苏② → 拿掉并收到隐藏 → 苏②成功 → 撤回恢复原帧 → 杭①成功 | 0 → 0 → 0 → 0 → 0 → 0 | 恢复的帧仍是上海。旧慢回复无效。 |
| 快到时缺席，未通知隐藏 | 点杭① → 点苏② → 拿掉 → 苏②成功且主程序此时处理 → 撤回恢复原帧 → 杭①成功 | 0 → 0 → 0 → 甲苏 → 0 → 0 | 处理时查不到实例，快请求落空。若推迟到恢复后才处理，能否采纳要重新看当时的实例和修订。 |
| 旧请求已经发出 | 点杭① → 杭①成功 → 仍看着修订 7 点苏② → 苏②成功 | 0 → 甲杭 → 0 → 甲苏 | 已发出的消息收不回。若杭州先被采纳，苏州可能因修订过期而落空。 |

## 双卡顺序

甲仍为首页 `1`。乙是桌面 `desktop/1`，也从上海、修订 7 开始。两张都属于正在试的同一个包。下面每行重新开始。也可换成桌面 `desktop/1` 和 `desktop/2`，按实际完整编号替换消息中的实例。

| 情形 | 先后顺序 | 两端每步发什么 | 最后能判断什么 |
| --- | --- | --- | --- |
| 甲收到新帧，乙还在等 | 甲点杭① → 乙点杭② → 甲点苏③ → 苏③成功 → 甲收到苏州新帧 → 杭①成功 → 杭②成功 | 0 → 0 → 0 → 甲苏 → 0 → 0 → 乙杭 | 甲显示苏州。甲的修订变化和旧回复都不影响乙。乙是否显示杭州要看乙的新帧。 |
| 仅乙更新 | 甲点杭① → 乙点苏② → 甲收到隐藏 → 苏②成功 → 甲恢复 → 杭①成功 | 0 → 0 → 0 → 乙苏 → 0 → 0 | 甲不补发。乙等自己的新帧。 |
| 甲失败，乙照常 | 乙点杭① → 甲点杭② → 甲点苏③ → 苏③失败 → 杭②成功 → 杭①成功 | 0 → 0 → 0 → 0 → 0 → 乙杭 | 甲没有配置请求。乙若未收到新帧仍显示上海。 |
| 恢复后再点同名 | 甲点杭① → 乙点杭② → 隐藏甲 → 恢复甲并点杭③ → 杭①成功 → 杭②成功 → 杭③成功 | 0 → 0 → 0 → 0 → 0 → 乙杭 → 甲杭 | 旧杭①不能清掉新杭③，也不能替乙提交。 |

想精确控制返回顺序，可以分批给等待回消息。先通知显示，再给每张卡发首帧。取消一栏按等待返回 `cancelled` 错误推演。两端都要另给新帧才能观察配置变化。

- Rust 参照[消息用例](../../plugin/tests/widget_redraw.rs#L95)创建 `Runtime::<Cities>::default()`，用 `turn` 逐批送消息。按 `timer/v1.wait` 的调用 id 分别回 [`Done` 或 `Failed`](../../api/src/message.rs#L134)，成功正文为 `null`。看每批返回的 `Outbound::WidgetUpdate`。
- Node 用[假主程序](../../node/fake.mjs#L67)取 `calls()`，按 id [`reply(id, null)` 或 `fail(id, code, message)`](../../node/fake.mjs#L166)，每步 `await host.settle()` 后看 `takeWidgetUpdates()`。

## 还没验的部分

这份示例未编译、未打包、未运行。表中没有实测结果。

- Windows 待验。两个包分别检查首页、桌面、跨位置双卡、拿掉再撤回和中英文窄卡。
- Mac 待验。两个包分别检查同一组顺序，另看首页暂藏再展开时，桌面那份是否仍按自己的选择更新。
