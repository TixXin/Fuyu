# 给别的插件留动作入口

这里有两个工具条、两个计数器。每个文件夹都是独立插件。可以先装任意一对，也可以四个都装。打包其中一个时不需要装另一个。

| 调用方向 | 工具条 | 贡献命令的计数器 |
| --- | --- | --- |
| Rust 调 Node | [Rust 清单](rust-bar/Cargo.toml) · [列出和执行](rust-bar/src/lib.rs) | [Node 清单](node-counter/package.json) · [处理命令](node-counter/src/index.ts) |
| Node 调 Rust | [Node 清单](node-bar/package.json) · [列出和执行](node-bar/src/index.ts) | [Rust 清单](rust-counter/Cargo.toml) · [处理命令](rust-counter/src/lib.rs) |

## 先看效果

1. 只启用工具条，打开它的页面。此时显示「暂无可用动作」。
2. 启用一个计数器。点工具条里的「加一」，应打开对应的计数器页面，数字增加一。
3. 两个计数器都启用后，两个工具条都应列出「Rust 计数器 · 加一」和「Node 计数器 · 加一」。两条命令都叫 `add`。点哪一条就只改哪家的数。
4. 停用或卸载一个计数器，只撤下它的按钮。两个都停用，恢复空态。只关掉一个工具条，另一个还能用。把一个工具条的位置版本改成 2 后，原来的第 1 版动作在它这里消失。

四个目录都从本地 SDK 取依赖。Rust 插件独立使用自己的 `[workspace]`。Node 插件按 [Node 开发指南](../../node/GUIDE.md) 准备开发依赖。分别在各自目录打包，入口和清单随包生成。打包的 Node 插件使用 `plugin.mjs`，Rust 插件使用 `plugin.wasm`。

## 清单怎么写

Rust 工具条在 `[package.metadata.fuyu]` 里写这两项。浮屿从安装记录拿到所有者 `@demo/rust-bar`，不允许在声明里另填 `owner`。

```toml
uses = ["commands/v1"]
action_slots = [{ name = "toolbar", version = 1 }]
```

Node 计数器在 `package.json` 的 `fuyu.commands` 里写自己的命令。这里只展示一个目标。

```json
{
  "id": "add",
  "title": { "zh": "加一", "en": "Add one" },
  "action_targets": [{ "owner": "@demo/rust-bar", "name": "toolbar", "version": 1 }]
}
```

反过来，Node 工具条在 `fuyu` 里写 `"action_slots": [{ "name": "toolbar", "version": 1 }]` 和 `"uses": ["commands/v1"]`。Rust 计数器在 `[[package.metadata.fuyu.commands]]` 下写 `action_targets = [{ owner = "@demo/node-bar", name = "toolbar", version = 1 }]`。同一命令能投向多个位置。贡献方只需实现原来的命令回调。

- 两个列表都可省略。每个插件最多声明 32 个位置，所有命令合计最多贡献 64 次。清单按出现顺序计数，超出的部分不匹配。
- 本地名只用小写英文字母、数字、连字符，以字母或数字开头，最多 64 字符。一个插件内同名位置只能声明一次。版本是 1 到 4294967295 的整数，跟插件包版本无关。
- 目标要写完整的 `@作者/插件名`。同一条命令不能重复填相同的所有者、位置名和版本。条目里都不能指定 `plugin` 或 `command`。命令归写它的插件。
- Windows 和 macOS 共用目录。双方各自的清单顶层 `systems` 都要包含当前系统，省略或空列表表示两端都支持。无需按运行时分开查。
- 打包会指出坏条目，比如 `commands[0].action_targets[1]`。读取已装清单时保留未知字段，跳过坏条目。普通命令仍按原规则列出。

## 列出、刷新和执行

工具条先订阅 `commands/v1.changed`，再调用 `list`。只保留匹配自己完整位置的命令。Rust 用 `Command.action_slots`，Node 从 `@fuyu-app/plugin` 导入 `CommandsV1` 和类型命名空间 `Contracts`，读 `Contracts.PluginsCommandsCommand.actionSlots`。老主程序不返回这个字段，按空列表处理。

列表沿用安装顺序，同一安装时间按插件 ID 排，同一插件内按清单顺序排。每条命令的位置按所有者、位置名、版本排序。目录只附上匹配的位置，没有整份清单。双方缺席、停用、平台不合或位置版本不同，都不匹配。没有匹配位置的命令仍可作为普通命令使用。

两个示例在页面显示、收到变化、漏事件或点刷新时都重查。发起新查询就清掉旧按钮，用本地序号丢弃迟到的答复。点按钮时再查一次，确认原位置仍有这对键。只有这一步成功才调 `run`，传贡献者的 `plugin` 和命令的 `id`。不要传位置所有者或按按钮标题查找。

`changed` 只提示目录有变，不带快照。查询和执行之间仍可能有变化。`run` 只复核命令双键。如果命令已撤销或贡献插件停用，通常返回 `not-found`。执行中断也可能已经产生效果。示例只刷新列表，不自动重试动作。当前只接不带输入、没有业务返回值的命令。
