# 从插件按钮打开系统文件选择框

在清单的 `uses` 里加上 `"dialog/v1"`。在按钮的动作处理函数里发起调用。主程序根据用户操作判断能不能打开窗口。启动、定时刷新和画界面时不要弹框。

每次调用只返回一次。插件拿到的是路径。选保存位置不会创建、覆盖或写入文件。起始位置、按钮文案和最终文件名交给系统和用户决定。

## 三种选择

| 目的 | Rust 插件的请求 | Node 插件的请求 | 确认后 |
| --- | --- | --- | --- |
| 选一个文件 | `OpenFiles::new()` | `open_files({})` | 一项的路径列表 |
| 选一批文件 | `OpenFiles::new().with_multiple(true)` | `open_files({ multiple: true })` | 按系统顺序返回全部路径 |
| 选一个目录 | `()` | `open_folder()` | 一个路径 |
| 选保存位置 | `SaveFile::new("报告 1.txt")` | `save_file({ name: "报告 1.txt" })` | 用户最后确认的路径 |

建议文件名必填。只传一个名字，可带扩展名。不要传目录、盘符、空白名字、`.`、`..`、斜杠、反斜杠、冒号或控制字符。用户可以改名。插件要用返回值。

<!-- only:rust -->
## Rust 插件

依赖 `fuyu-plugin` 和 `fuyu-system-integration`。在 `act` 里把结果交给自己的动作。这里的 `Act::FilesChosen` 接收 `Result<Option<Vec<String>>, Failure>`。

```rust
use fuyu_plugin::api::Caller;
use fuyu_system_integration::dialog::{Dialog, DialogV1, OpenFiles};

let dialog = cx.client::<DialogV1>();
cx.run(async move {
    dialog.open_files(Caller::default(), OpenFiles::new().with_multiple(true)).await
}, Act::FilesChosen);
```

`Ok(Some(paths))` 表示已选好，`Ok(None)` 表示用户取消。用 `Err(error) if error.is("busy")` 单独处理忙。调用者由主程序填写，插件不用自己标记。完整例子见 [Rust 入口](../../../src/fuyu/sdk/examples/dialog/src/lib.rs)。
<!-- /only -->

<!-- only:node -->
## Node 插件

从 `@fuyu-app/plugin` 导入 `DialogV1`。在 `act` 里调用同一个系统服务。`cx.run` 的两个回调把结果变成插件自己的动作。

```ts
import { DialogV1 } from '@fuyu-app/plugin'

const dialog = cx.service(DialogV1)
cx.run(
  dialog.open_files({ multiple: true }, { signal: cx.signal }),
  paths => paths === null ? { cancelled: true } : { paths },
  error => ({ code: error instanceof Error && 'code' in error ? error.code : 'failed' })
)
```

成功返回字符串数组，用户取消返回 `null`。目录和保存位置成功时返回单个字符串。失败时看错误的 `code`。完整例子见 [Node 入口](../../../src/fuyu/sdk/examples/dialog/src/index.ts)。
<!-- /only -->

## 返回值和失败

路径用绝对路径。Windows 统一用正斜杠，保留盘符或 UNC 的两个前导斜杠。macOS 上，服务保留 GPUI 返回的文件名。选择框能否选中应用包由系统决定，插件拿到的 `.app` 路径不会被展开。

| 操作 | 输入或用户选择 | 预期结果 |
| --- | --- | --- |
| 多选 | `C:\照片\甲 图.png` 和 `C:\照片\乙 图.png` | `["C:/照片/甲 图.png", "C:/照片/乙 图.png"]` |
| 选目录 | `\\nas\共享\归档 目录` | `"//nas/共享/归档 目录"` |
| 选文件 | 系统返回 `/Applications/示例 工具.app` | `["/Applications/示例 工具.app"]` |
| 选保存位置 | 建议名为 `报告 1.txt`，用户改成 `报告 2.txt` | 例如 `"/Users/me/报告 2.txt"` |
| 取消 | 关闭选择框或点取消 | Rust 收到 `Ok(None)`，Node 收到 `null` |
| 再点一次 | 上一个插件选择框仍开着 | `busy`，第一单照常等，不排队 |

- `unsupported` 表示缺少用户动作或插件身份。`bad-params` 表示参数不对。
- `not-ready` 表示服务或窗口不可用，也可能是界面已断开。只剩后台转发事件的窗口时也会收到这个错误。`failed` 表示系统选择框报错。
- `too-large` 表示超过 256 项，或全部路径合计超过 512 KiB 的 UTF-8 文本。不会截取一部分。
- `bad-result` 表示返回项数不对，或路径不能无损表示为有效的 UTF-8 绝对路径。系统层直接报错也可能收到 `failed`。
- 三个方法的调用时限都是 300 秒。超时会收到 `timeout`。上层调用的时限可能更短。

macOS 的 GPUI 可能在返回前过滤无法转换的 URL。另存时，macOS 15 及以上还可能去掉疑似重复的扩展名。服务只能检查收到的路径。

Rust 丢弃等待中的调用，或 Node 中止传入的 `AbortSignal`，都会使请求失效。Node 主动中止会收到 `cancelled`。插件停用、重载或窗口断开后，已打开的系统框可能还在。关掉它之前，其他插件请求仍会收到 `busy`。之后选好的路径不会交给新实例。不要自动重试。

## 用假选择框开发

<!-- only:rust -->
[Rust 用例](../../../src/fuyu/sdk/examples/dialog/src/tests.rs) 用 `FakeDialog::push` 排入成功、取消和失败。直接调用时，`FakeDialog::default()` 检查 `Caller.by_user`。插件测试用的假主程序不填这个字段，用 `FakeDialog::for_clicks()` 模拟点击。没有排入答复时返回 `not-ready`。不需要打开真实窗口。
<!-- /only -->

<!-- only:node -->
[Node 用例](../../../src/fuyu/sdk/examples/dialog/test.mjs) 用 `fake(plugin).serve(DialogV1, ...)` 控制结果。返回路径表示确认，返回 `null` 表示取消，抛出带 `code` 的错误表示失败。不需要打开真实窗口。
<!-- /only -->
