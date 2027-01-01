# 页头按钮

| 声明 | 限制 | 例子 |
|---|---|---|
| `kind = "island.header/v2"`，`id = "button"` | 每个插件最多 1 个。省略 `pages` 或写 `[]` 不限页。非空数组全都没匹配就不显示 | [防休眠](../../../src/fuyu/plugins/keep-awake/Cargo.toml#L36) 写 `pages = ["agents"]`，会选中所有同短名插件的岛页 |

只选一家用插件全名 `["@a/agents"]`，只选一页用完整页键 `["@a/agents#detail"]`。见[「同步」按钮的 Rust 和 Node 写法](header-pages.md)和[匹配规则](../../../src/fuyu/app/fuyu/src/plugins/headers/targets.rs#L11-L35)。
