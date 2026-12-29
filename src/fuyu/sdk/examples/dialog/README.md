# 用自己的按钮选路径

选一种写法，把入口和 [text](text) 复制到插件模板。保留模板的包信息、图标和岛页 `main`。在清单的 `uses` 里加上 `"dialog/v1"`。完整接口见[系统文件选择框](../../../../../docs/plugins/next/dialog.md)。

- Rust 插件用 [src/lib.rs](src/lib.rs) 和 [src/tests.rs](src/tests.rs)。保留 `fuyu-plugin` 和开启 `derive` 的 `serde`，加上同一套 SDK 的 `fuyu-system-integration`。
- Node 插件用 [src/index.ts](src/index.ts) 和 [test.mjs](test.mjs)。用本地 `@fuyu-app/plugin`，在 `package.json` 的 `fuyu` 里写 `"runtime": "node"`。用例直接导入 TypeScript 入口，需要支持去除类型的 Node。

点「选文件」可一次选多个。点「选目录」只回一个目录。点「选保存位置」后可以改建议名。示例只显示选了几项，不保存路径，也不写文件。两份用例依次模拟选两个文件、选一个目录、选保存位置、取消、忙和系统失败。
