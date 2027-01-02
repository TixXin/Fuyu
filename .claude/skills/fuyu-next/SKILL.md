---
name: fuyu-next
description: >
  ALWAYS invoke BEFORE writing or changing anything under src/fuyu/, the pure Rust Fuyu (installed as
  Fuyu Next): the island, settings window, kit components, kernel, plugin SDK and contracts, or a plugin
  in src/fuyu/plugins/, including a one-line fix, a copy or layout tweak, or a new test. Do NOT edit
  src/fuyu/ without loading this skill first. Do NOT invoke for the Tauri app under src/desktop/, v3
  plugins under plugins/v3/official/ (fuyu-official-plugin), publishing Fuyu Next (fuyu-release), or
  measuring and explaining its memory (fuyu-next-memory).
  触发：改新版、改 rust 版、rust fuyu、fuyu next 有个 bug、新设置窗口、新版的岛、加个 kit 组件、
  加一项系统能力、改契约、改 sdk、写个 rust 插件、dev:next 编不过、点了没反应、设置没存上、
  改完规范也更新一下。
---

# 改纯 Rust 新版（`src/fuyu/`）

规矩本体在 `src/fuyu/` 下的三份 `AGENTS.md`，这里只排顺序、指路、管收尾时怎么更新它们。

做完的标准：自己改的文件编译没有错误和新警告；界面改动看过图；这次发现规范缺的、错的，已经和代码一起改掉（最后一节）。最容易漏的是最后这一条。

## 顺序

1. **读规则**：`src/fuyu/AGENTS.md` 都要读。改 `app/` 再读 `src/fuyu/app/AGENTS.md`，改 `sdk/` 再读 `src/fuyu/sdk/AGENTS.md`。有任务编号或 issue 的，先走 `fuyu-task`。
2. **看有没有别人在改**：`git status --short src/fuyu`、`git log --oneline -10 -- <要改的目录>`。同一个模块常有几个会话轮流改，刚修过的行为别改回去。
3. **按要做的事查一节文档**，不整份读：

   | 要做的 | 查哪里 |
   |---|---|
   | 新代码放哪、能引用谁 | `docs/architecture/rust-rewrite/layout.md`「谁能引用谁，谁来拦」 |
   | 界面 | `src/fuyu/app/kit/README.md` 的组件表；插件画的界面再看 `docs/architecture/rust-rewrite/view-components.md`「界面树的规矩」 |
   | 插件的界面放到哪、谁能占岛 | `docs/architecture/rust-rewrite/shell-framework.md`「接入点：插件的界面能放到哪」「谁能占岛：一套仲裁」 |
   | 系统能力 | `docs/architecture/rust-rewrite/system-capabilities.md`「所有能力共用的规矩」 |
   | 写插件 | `src/fuyu/sdk/GUIDE.md`，用 Node 写的看 `src/fuyu/sdk/node/GUIDE.md`，按关键词搜，都很长 |
   | 旧版有的功能，新版该是什么表现 | `docs/architecture/rust-rewrite/features.md`「行为清单」，那里列了去哪份清单找 |

4. **改**：契约先行，顺序是 `sdk/`、提供它的、用它的。
5. **看编译**：用户开着 `pnpm dev:next` 就读它的日志，做法和日志位置见 `src/fuyu/AGENTS.md`「编译和测试」；没开就只编改到的包：`pnpm heavy -- cargo check --manifest-path src/fuyu/app/Cargo.toml -p <包名>`。不跑测试和 clippy（用户定），写了测试就在汇报里说没跑。
6. **看画面**：组件出图用 `src/fuyu/app/kit/README.md`「预览程序」的 `--shoot`；设置窗口出图用 `pnpm heavy -- cargo run --manifest-path src/fuyu/app/Cargo.toml -p app-shell-settings --example fresh -- --shoot <文件夹> <页> zh light`，页名写错会列出全部。
7. **更新规范**（下一节），和代码放同一个提交，再提交、报提交号。

## 容易走错的地方

- 现在的文档有一部分是开工前写的方案，和代码不一样时以代码为准，并按下一节处理。
- 开发版默认一个插件都没有：`src/fuyu/app/packaging/bundled.json` 是用户要求清空的，不往里加。开发版里开着的官方插件会自动用本地源码，没装或关着的用 `pnpm dev:next --plugin <文件夹名>` 试。改完怎么确认进了岛，看 `src/fuyu/AGENTS.md`「编译和测试」。
- 同名的东西新旧各有一套：天气、待办这些插件在 `src/fuyu/plugins/` 和 `plugins/v3/official/` 都有，`fuyu-motion`、`fuyu-view-controls`、`fuyu-agent-harness` 讲的是旧版的 CSS 和 TS。用户没说哪版，看他说的界面在哪版里，分不清就问。
- 点了没反应、改了又跳回去、关了再开还是旧样子，先对照 `src/fuyu/app/AGENTS.md`「界面和输入」逐条排查，这几类 bug 多半是其中一条。

## 收尾时更新规范

提交前过一遍，碰到哪条就改哪份，不留到以后：下一个会话只看得到文件，看不到这次对话。

| 这次碰到 | 改哪里 |
|---|---|
| 新坑，程序能判断 | 引用、起名、源码写法、清单加进 `scripts/check/check-rust-crates.mjs`；组件缺东西加进 `src/fuyu/app/kit/tests/complete.rs`。不再写文字 |
| 新坑，只能靠人记，换个地方还会踩 | 主程序的写 `src/fuyu/app/AGENTS.md`，契约和类型的写 `src/fuyu/sdk/AGENTS.md`，两边都用得上的写 `src/fuyu/AGENTS.md`。一句做法加半句原因 |
| 规则已经由检查拦了 | 删掉那条文字；检查的报错说不清为什么的，留一句 |
| 改了契约或给插件用的接口 | `src/fuyu/sdk/GUIDE.md`；Node 也能用的再改 `src/fuyu/sdk/node/GUIDE.md`，并重新生成 Node 开发包 |
| 加了或改了 `kit` 组件 | `src/fuyu/app/kit/README.md` 的表 |
| 目录、包、引用方向、命令变了 | 三份 `AGENTS.md`、本文件、`docs/architecture/rust-rewrite/layout.md` 里提到它的地方 |
| 规则和代码对不上 | 标着「用户定」的不改意思：代码错了改代码，拿不准问用户。没标的用 `git log -S` 看哪边是后来改的，照后来的改 |
| 用户当场定了规矩 | 写进管那个目录的规则文件，标「用户定」 |
| 内存、常驻、缓存 | 加载 `fuyu-next-memory`，照它的来 |

- 改规则文件和本文件前加载 `fuyu-skill-writing`。加一条前先看能不能并进已有的，这几份每个会话都要整份读。
- **不写**：进展、日期、任务编号、提交号、是哪次踩的；只出过一次、已经有测试守住的 bug；看代码或 `--help` 就知道的。
- 改完跑 `pnpm heavy -- node scripts/check/check-doc-paths.mjs`：规则里提到的路径、节名、`pnpm` 命令、包名不在了会报。改了检查脚本，另跑那个脚本本身。
