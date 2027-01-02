# src/fuyu/AGENTS.md

纯 Rust 版浮屿。根 `AGENTS.md` 照样守，这里只写新版不同的地方。设计在 `docs/architecture/rust-rewrite/`：目录和引用规矩看 `layout.md`，功能拆成哪些插件看 `features.md`，插件清单的键看 `docs/architecture/plugins/v4-rust-plugins.md`「清单」。动手前加载 `fuyu-next` skill（顺序、坑、收尾时改哪份规范）。改 `src/fuyu/app/` 另读 [app/AGENTS.md](app/AGENTS.md)，改 `sdk/` 另读 [sdk/AGENTS.md](sdk/AGENTS.md)。

## 四个文件夹，谁能引用谁

| 文件夹 | 是什么 | 能引用 |
|---|---|---|
| `sdk/` | 契约和开发包，MIT | 只有 `sdk/` |
| `plugins/<id>/` | 一个插件一个文件夹，平放 | 只有 `sdk/`；插件之间只走 `sdk/contracts/` 里的契约 |
| `app/` | 主程序，另一个工作区 | `sdk/` 和 `app/` 里排在下面的；看不见插件 |
| `page/` | 画插件原生页面的小程序，单独一个工作区和锁文件 | 谁都不引，和主程序只走管道，一行一条 JSON |

- **不引用旧目录**（`src/desktop/`、`packages/`、根下的 `plugins/`），`include_str!`、`#[path]` 也算，只有 `docs/releases/` 能引。旧代码可以抄过来。旧版一行不动。
- **抄进 `sdk/` 前先看是谁写的**：旧版 Rust 里有别人写的 AGPL 代码，不能变成 MIT。`packages/plugin-services`、`packages/plugin-view` 本来就是 MIT，可以抄。
- **主程序不链接 NSH**，只有 `page/` 用，版本锁死：链进来关掉页面后内存还不回去，崩了会带垮浮屿。两头的消息在 `page/src/talk.rs` 和 `app/fuyu/src/plugins/popups/native/`，要一起改。
- 这些由 `node scripts/check/check-rust-crates.mjs` 拦（`pnpm check` 和 CI 都跑）。

## 起名

- 插件：文件夹名就是 id（`plugins/todos` 是 `@fuyu/todos`），包名同文件夹名。旧版官方插件的 id 照旧。
- 其余包名照路径：`sdk/view` → `fuyu-view`，`sdk/system/net` → `fuyu-system-net`，`app/system/net` → `app-system-net`。例外是命令行 `sdk/cli` → `fuyu-command`，因为旧版已有 `fuyu-cli`。
- 只给一个系统的代码放 `win.rs`、`mac.rs` 或同名文件夹，CI 靠它决定开不开 Mac 机器。

## 编译和测试

在仓库根上跑（cargo 的配置和工具链按当前目录找）：

```bash
pnpm heavy -- cargo test --manifest-path src/fuyu/Cargo.toml -p <包名>
pnpm heavy -- cargo test --manifest-path src/fuyu/app/Cargo.toml -p <包名>
pnpm heavy -- cargo run --manifest-path src/fuyu/Cargo.toml -p fuyu-command -- plugin build <插件的文件夹>
```

- 依次是测插件和 `sdk`、测主程序、编插件。改 `page/` 写 `--manifest-path src/fuyu/page/Cargo.toml`，看效果用 `pnpm dev:next --page`；它单独发版，改了消息格式或换了 NSH 都要加 `PROTOCOL`，见 `app/packaging/README.md`「发原生页面的小程序」。clippy 带 `--all-targets -- -D warnings`。
- 只编改到的包：编整个工作区占的核多一倍。测试开发中不跑，推 PR 时由 CI 跑（根 `AGENTS.md`「验证」）。
- **完工前读 `dev:next` 编译日志**（用户定）：`pnpm dev:next` 每次编译都会把最新结果写到 `src/fuyu/app/target/dev/last-build.log`（含 `status: building|ok|failed` 和去色后的完整编译输出）。改完 `src/fuyu/` 准备提交前，若存在该日志且同目录 `watch.pid` 存活（说明用户正开着 `pnpm dev:next`），读取它确认自己改过的文件没有编译错误或新警告：若 `status` 仍是 `building` 或 `started` 早于自己最后一次保存，等它落盘再看；只修落在自己文件上的问题，不要顺手改其他会话未提交文件的报错（在汇报中说明即可）。不要自己另起 `cargo` 抢核。
- **改了插件要让用户在开发版的岛上当场看到**（用户定）：用户开着 `pnpm dev:next` 时，开发版里开着的官方插件保存后自动重编、就地换上，改 `sdk/` 也会带上它们。交活前读同目录的 `last-plugins.log`（插件的编译单独记在这里），再看开发版数据目录的 `logs/fuyu.log` 里这个插件在自己最后一次保存之后又有一行 `Running`，没有就不算交活。插件在开发版里关着或没装时不替用户打开，汇报里写明要去设置里打开才看得到。在独立克隆里改的，搬回主工作区才会进岛。不叫用户重启 `pnpm dev:next`（用户定）：它开一次就一直用，监听脚本更新会自己换上，换不上就把脚本修到能换上。
- **改了只在 Mac 上编的代码**（`cfg(target_os = "macos")`、`mac.rs`），提交前让远程按 Mac 目标查一遍，不然第一次编就是在用户的开发版里：`pnpm heavy -- cargo check --manifest-path src/fuyu/app/Cargo.toml --target aarch64-apple-darwin -p <包名> --tests`。`kit`、`kernel`、`shell/` 下的包、`sandbox` 都能查；要编 C 代码的包（报 `aws-lc-sys`、`zstd-sys`、`objc2-exception-helper` 编不了，如 `system/net`、`system/machine`、`system/capture`、`system/sound`、`page/`、主程序）查不了，在汇报里写明没编过。
- 构建目录是 `src/fuyu/target/agents` 和 `src/fuyu/app/target/agents`，`pnpm heavy` 按 `--manifest-path` 选，不手设。

## 改契约

- 顺序：先改 `sdk/`，再改提供它的，再改用它的。一个契约一个文件，改契约单独一个提交。
- M5（开放第三方上架，定义见 `docs/architecture/rust-rewrite/prd.md`「分几步，你什么时候能用上」）之前可以改，谁改谁把用到的一起改掉；M5 起只加不改。
- 契约改完跑 `node src/fuyu/sdk/node/scripts/generate.mjs`，和契约一起提交：Node 开发包的类型是从 Rust 生成的，漏了由 `check-rust-crates.mjs` 拦。
- 第三方库的版本只写在工作区根的 `Cargo.toml`；插件要新的库先找总管。`sdk/` 用到的库在两份锁文件里版本要一样。
- `sdk/` 的清单写坏，两个工作区一起停。提交带 `Cargo.toml` 时钩子会跑 `cargo metadata`。

## 代码规矩

- 注释只有一种：`sdk/` 公开接口写 `///`（第三方在编辑器和 docs.rs 上靠它）。别处照根规则不写。
- 插件不写 `unsafe`。
- 用户可见的字放插件的 `text/zh.toml`、`text/en.toml`，两份的键一样。
- 大小：小插件的 `.wasm` 600 KB、大的 1 MB，量 `fuyu plugin build` 打出来的（插件代码整份进内存；数和来由见 `docs/architecture/rust-rewrite/layout.md`）；一个包过 2 万行要写理由；一个 `.rs` 文件照根规则 800 行。

## 插件

- 新建用上面第三条命令，把 `plugin build` 换成 `plugin new`，文件夹写 `src/fuyu/plugins/<id>`。它带出来的 `GUIDE.md`、`AGENTS.md`、`.gitignore` 是给仓库外的作者的，删掉。
- **`CHECKLIST.md`**：建文件夹时从 `docs/architecture/rust-rewrite/features.md`「行为清单」列的五份和 `docs/architecture/rust-rewrite/checklists/` 下它自己的那份抄归它的条目，再列旧代码的全部修复提交，每条标「有测试」「新版没这回事」或「已加条目」。没标完不算做完。做完一条勾一条，转正后删。
- 测试在 `tests/*.rs`，用假的主程序在普通电脑上跑；旧版写出来的真文件去掉隐私放 `plugins/<id>/tests/samples/`，旁边放期望结果。
- 只能在 Mac 真机上看的，记进 `docs/architecture/rust-rewrite/mac-queue.md`，不停下来等。

## 提交

- 标题写 `feat(next/<插件或部分>): …`，发旧版时靠 `next` 把新版的提交分出去。Fuyu Next 已经公开发版，用户能感觉到的照根规则写 `Release note:`。
