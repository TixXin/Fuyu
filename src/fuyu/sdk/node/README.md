# @fuyu-app/plugin

浮屿的 Node 插件开发包。MIT，ESM，无运行时依赖。用 TypeScript 或 JavaScript 写状态、界面和动作。主程序负责画界面。开发机需要 Node 22.12 以上。

## 从计数器开始

在浮屿仓库根目录执行。`--sdk` 让项目直接使用这份开发包；不带它就从 npm 取。

```sh
fuyu plugin new counter --runtime node --author sample --sdk src/fuyu/sdk
cd counter
npm install --ignore-scripts
fuyu plugin check
fuyu plugin build
```

开发工具只装在作者电脑上。输出在 `target/fuyu/counter/`。接好 Node 宿主的开发版可以用 `fuyu plugin dev --app <主程序路径>` 试换插件。

[计数器源码](examples/counter/src/index.ts) · [开发指南](GUIDE.md) · [公开类型](index.d.ts) · [假主程序](fake.d.ts)

## 维护契约

在本包目录执行。第一条更新生成物，第二条只比对。第三条运行包内测试。

```sh
node scripts/generate.mjs
node scripts/generate.mjs --check
node --test test/*.test.mjs
```

生成器读取相邻的 `api`、`view`、`system` 和 `contracts`。它识别当前契约用到的 Rust 声明和 Serde 属性。新增手写序列化、跨包类型或宏语法时，同步补充生成器和双向样例。不要手改 `generated/`。

## English

This MIT-licensed ESM SDK has no runtime dependencies. Write state, views and actions in TypeScript or JavaScript. Fuyu renders the view. Use Node 22.12 or later on the development machine.

Run the first block from the repository root. The `--sdk` option points to this local SDK; leave it out to take the SDK from npm. Install development tools on the author's machine only. The output is in `target/fuyu/counter/`. With a Node-capable host, use `fuyu plugin dev --app <path>` for live updates.

Read the [counter](examples/counter/src/index.ts), [guide](GUIDE.md), [public types](index.d.ts) and [fake host types](fake.d.ts). Run the second block in this package to regenerate contracts, check for drift without writing files, and run tests. The generator reads the adjacent Rust crates. Extend it and add wire fixtures for new custom serializers, cross-crate types or macro syntax. Keep generated files under version control.
