# 两个插件互相调用

[`rust/`](rust/src/lib.rs) 和 [`node/`](node/src/index.ts) 各提供一个形状相同的记数服务，也调用对方那份。两个包都用 `fuyu plugin build` 打包，装进浮屿并启用。Node 示例先按 [Node 开发指南](../../node/GUIDE.md) 装好开发依赖。

| 插件 | 提供 | 调用和订阅 |
| --- | --- | --- |
| `@demo/rust-tally` | `@demo/rust-tally/v1` | `@demo/node-tally/v1` |
| `@demo/node-tally` | `@demo/node-tally/v1` | `@demo/rust-tally/v1` |

每个服务有一个方法 `add`（收 `{ "by": 1 }`，回 `{ "total": n }`）和一路状态 `total`。打开任一插件的岛页，点按钮让对方加一。对方的页面和自己页面上「对方」那一行一起变。只开一个插件时点按钮，「对方」那一行显示 `not-ready`。

Windows 和 macOS 都能用。这份示例没在真机上跑过。
