# 出错了怎么办

| 看到 | 原因和办法 |
|---|---|
| 建出来的是 Rust 项目 | `new` 时漏了 `--runtime node` |
| `check` 找不到 TypeScript 或 esbuild | 先在项目里跑 `npm install --ignore-scripts` |
| 外部导入报错 | 依赖要能打进一个文件，只有 Node 内置模块能留在外面。带原生模块的 npm 包用不了 |
| 要先下载 Node | 主程序那边还没有 Node。联网等它准备好，或先用假主程序试 |
| `undeclared` | 用到的服务没写进 `fuyu.uses`。名字是运行时拼出来的要自己写 |
| `not-ready` | 提供这个服务的插件没装或没开 |
| `bad-params` | 参数对不上类型。64 位整数要用 `bigint`，例如 `8000n` |
| 点了没反应 | 动作要是能存成 JSON 的值，里面不能有 `bigint`、函数和 `undefined` |
| 状态没保存 | 状态最多 1 MB，而且只能放能存成 JSON 的值 |
| 保存后岛上没变 | 装好的 Fuyu Next 要先在「设置 → 更多 → 开发者」打开「开发者模式」 |
