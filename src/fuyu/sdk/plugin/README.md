# fuyu-plugin

Write plugins for [Fuyu Next](https://github.com/TixXin/fuyu) in Rust. A plugin keeps some state, returns a tree of components for it and answers actions; Fuyu draws the interface and saves the state.

用 Rust 给 Fuyu Next 写插件：你写状态、界面和动作，浮屿负责画界面、存状态。

```sh
rustup target add wasm32-wasip1
cargo install --git https://github.com/TixXin/fuyu fuyu-command --locked
fuyu plugin new my-plugin --author me
```

- [用 Rust 写第一个插件](https://github.com/TixXin/fuyu/blob/main/docs/plugins/next/start-rust.md)
- [开发指南 / Guide](https://github.com/TixXin/fuyu/blob/main/src/fuyu/sdk/GUIDE.md)

System abilities are in the `fuyu-system-*` crates and what plugins offer each other in `fuyu-contracts-*`. MIT.
