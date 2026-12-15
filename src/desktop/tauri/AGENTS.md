# Rust / Tauri 规则（src/desktop/tauri/）

适用于 `src/desktop/tauri/` 下的所有文件，在根目录 [AGENTS.md](../../../AGENTS.md) 的基础上补充原生侧细则。各模块从旧位置迁到新位置的映射见 [docs/architecture/history/migration-map.md](../../../docs/architecture/history/migration-map.md)。

## 目标结构

```text
src/desktop/tauri/src/
├── main.rs                # 只调用 fuyu_lib::run()
├── lib.rs                 # 只有 mod 声明和 run()：插件、setup、托盘、collect_commands!（汇总各模块的 tauri_commands!）
├── <功能>/ 或 <功能>.rs     # 每个功能一个模块，清单在下面说的地图里
├── home_dir.rs            # 家目录：浮屿的数据目录只从这里取 fuyu_home(app.path())，不要直接调 app_data_dir()；纯路径解析、状态与锁在 crates/fuyu-base，这里重导出并保留 Tauri 命令与迁移接线
├── fs_write.rs            # 整份替换应用数据目录里的文件（重导出自 crates/fuyu-base::fs_write）：先写旁边的 .tmp 再改名；别的程序暂时占着时稍等重试
├── user_error.rs          # 用户看到的错误（重导出自 crates/fuyu-base::user_error）：错误码、文案参数和外部原话；Mac 上的 unsupported() 和此处的 unsupported_commands!；错误码清单在 crates/fuyu-base/src/user_error_codes.json，Rust 测试核对它和全工作区 UserError::new 一致（code 只能写字面量），tests/unit/system/native-error.test.mjs 核对它和 errors.ts 的文案一致
├── platform.rs            # 两个平台都有的平台层模块：重导出 crates/fuyu-platform::platform，加留守壳层的跨平台模块（Windows 上取 win32/，macOS 上取 macos/）
├── macos/                 # macOS 平台层壳层（引用 Tauri 或业务模块的留守文件）+ 重导出 crates/fuyu-platform::macos，是允许 unsafe 的地方
└── win32/                 # Win32 / COM 壳层（引用 Tauri 或业务模块的留守文件）+ 重导出 crates/fuyu-platform::win32，是允许 unsafe 的地方
```

每个模块管什么、子文件怎么分、有哪些命令和事件、Mac 上换成哪个文件，在 [docs/architecture/src-tauri-map.md](../../../docs/architecture/src-tauri-map.md)。那份是用来查的：动一个模块前搜它那一行（`grep -n "<模块名>" docs/architecture/src-tauri-map.md`），不用整份读；新增、移动、删除模块，或模块的职责、命令变了，在同一提交里改它。

`src/desktop/tauri/crates/` 放和 `src/desktop/tauri` 同在一个 Cargo 工作区（`src/desktop/tauri/Cargo.toml` 的 `[workspace]`，构建目录仍是 `src/desktop/tauri/target`）的独立 crate，`cargo test`、clippy 默认连它们一起跑：

- `crates/fuyu-base`：不依赖 Tauri 的底层共用包（`UserError` 与 `user_error_codes.json`、原子写文件 `fs_write`、家目录解析/状态/锁 `home_dir`、日志脱敏 `log_redact`）；`#![forbid(unsafe_code)]`，`plugin-base` feature 可选开启 `ServiceFailure` 实现。禁止依赖 Tauri 与 `fuyu-platform`（`tests/unit/settings/feature-boundaries.test.mjs` 检查）。
- `crates/fuyu-platform`：不依赖 Tauri 的双端系统平台层（Windows `win32/` 与 macOS `macos/` 的安全封装，以及 16 个同名 `platform::*` 模块；6 个 WebView2 COM 模块在可选 `webview2` feature 下），依赖 `fuyu-base`。允许 `unsafe`。禁止依赖 Tauri（`tests/unit/settings/feature-boundaries.test.mjs` 检查）。
- `crates/fuyu-kernel`：不依赖 Tauri 的共享内核：命令表 `CommandTable`、设置、提醒出口、同步，以及各领域的后台逻辑，依赖 `fuyu-base` 和 `fuyu-platform`。新的后台逻辑默认写在这里；`src/` 里同名模块多半只剩 Tauri 命令薄壳和转发，改逻辑前先看内核里有没有本体。怎么接设置、事件、提醒见 [headless-kernel-plan.md](../../../docs/architecture/headless-kernel-plan.md)「底座怎么用」；`#![forbid(unsafe_code)]`，`ts-rs` feature 仅由主包 `[dev-dependencies]` 启用。禁止依赖 Tauri（`tests/unit/settings/feature-boundaries.test.mjs` 检查）。
- `crates/plugin-base`：插件平台第 3 版基座的 Rust 部分（找 Node、和宿主之间的 JSON-RPC、看管宿主：就绪、心跳、退避重启、停止）。不能依赖 `src/desktop/tauri` 的任何模块，也不写 `unsafe`：作业对象和进程组由使用方经 `Containment` 提供（浮屿的在 `src/plugin_kernel/containment.rs`）。协议见 [v3-boundary.md](../../../docs/architecture/plugins/v3-boundary.md)。
- `crates/plugin-base-macros`：过程宏 `#[host_service("<方法>")]`，经 `plugin_base::host_service` 使用，把领域函数登记成插件宿主能调的 Rust 方法；参数和返回值的类型要在测试构建里派生 `ts_rs::TS`，写法见 [v3-services.md](../../../docs/architecture/plugins/v3-services.md)「Rust 那条路」。
- `crates/fuyu-cli`：`fuyu` 命令行（二进制名 `fuyu-cli`），从终端调岛的本机接口（`fuyu activity …` 等），`fuyu mcp` 把它做成 MCP 服务给 AI 代理用；只经 HTTP 和岛通信，不依赖 `src/desktop/tauri` 的模块。
- `crates/sherpa-runtime`：语音输入（C80）在运行时用 `libloading` 加载下载来的 sherpa-onnx 2.0.1 C API 动态库，只包了离线识别（SenseVoice）用到的几个函数和配置结构体（布局按 2.0.1 的 `c-api.h`，有测试核对大小和偏移）。这是 `win32/`、`macos/` 之外唯一允许 `unsafe` 的地方（2026-11-15 用户定），对外只暴露安全的 `Runtime` / `Recognizer`；升级 sherpa-onnx 版本时要同时改这里的结构体、`VERSION` 和 `voice_input/packs.rs` 的下载地址和 SHA-256。

## lib.rs 与模块组织

- `lib.rs` 只做组装：`mod` 声明、插件注册、`setup`、托盘创建、命令注册。不写业务逻辑、不定义命令。
- 命令清单不写在 `lib.rs`：每个有命令的模块在自己的 `mod.rs` 里用 `tauri_commands!` 宏列出命令（写 `crate::` 开头的完整路径，例如 `crate::mail::refresh_qq_mail`，子模块的命令也列在顶层模块里），`lib.rs` 的 `collect_commands!` 把各模块的清单串成一个 `generate_handler!`。新增命令只改所在模块的 `tauri_commands!`；新增一个有命令的模块时，才在 `collect_commands!([] ...)` 里加上模块名。`tauri_commands!` 要放在内联测试模块之前（clippy `items_after_test_module`）。
- 文件超过 800 行或承担多个职责时，改成目录模块 `foo/mod.rs` 加子文件。常见的拆法：

  | 文件 | 内容 |
  |---|---|
  | `mod.rs` | `#[tauri::command]` 薄层、`init()`、对外类型 |
  | `service.rs` / `state.rs` | 后台线程、全局状态、事件推送 |
  | 领域文件（如 `content.rs`、`geometry.rs`） | 纯逻辑，便于单测 |
  | `tests.rs` | 测试模块，超过 150 行时从源文件中移出 |

- 模块对外只暴露命令、`init()` 和前端需要的类型，其余用 `pub(crate)` 或保持私有。
- 不新建 `utils.rs`、`common.rs` 这类杂物模块。确实有通用代码时，按用途命名（例如 `win32/registry.rs`、`fs_write.rs`）。

## 命令

- 命令的错误用 `user_error::UserError`：`UserError::new("<模块>.<情况>", "英文原文")`，需要填值用 `.arg`，外部程序、服务、系统的原话用 `.detail`；新 code 同时在 `src/desktop/ui/i18n/sections/errors.ts` 写中英文文案，测试断言 `code()` 而不是文字。还没迁移的模块返回 `Result<T, String>`（英文、让用户能读懂），`?` 会把字符串转成 `UserError`（code `plain`，前端原样显示）。
- 会阻塞的命令，或调用窗口、COM、Windows UI 的命令，声明为 `async`，避免阻塞 IPC 线程（在 Windows 上可能死锁，见 `settings_window/mod.rs`）。
- 命令函数保持薄：只做参数校验，然后调用服务或领域函数。
- 命令名就是函数名，属于对外契约。纯重构中可以移动函数所在模块，但不能改函数名或参数名。
- 事件名定义为模块内的 `const`，向特定窗口发事件时使用窗口 label 常量（例如 `settings_window::WINDOW_LABEL`），不写字面量。
- **命令和事件不返回密钥明文**（E36.3.7）：返回值和事件里不放密码、令牌、API 密钥、授权码，前端只拿 `has_xxx → bool` 这类状态；要用密钥的请求在 Rust 里拼好发出去。带密钥的网址发请求时，错误里去掉网址（reqwest 错误先 `without_url()`，或 `redact`）再 `.detail`。`pnpm check:secrets`（`scripts/check/check-secret-fields.mjs`）扫带 `Serialize` 的结构体，字段名像密钥、类型是字符串或 `Value` 的会报错；只写文件、不交给窗口的配置和例外登记在 `scripts/check/secret-fields-allowlist.json`，每条写理由，新增要在 PR 正文说明。规则和例外名单见 [v3-secrets.md](../../../docs/architecture/plugins/v3-secrets.md)。
- 新增命令后，同步更新前端对应的 `api.ts`；用到插件权限时更新 `capabilities/default.json`。新窗口的 label 必须加入 capabilities 的 `windows` 列表。

## 错误处理

- 生产代码禁止使用 `unwrap()` 和 `expect()`。只有在能证明不会失败时才允许使用（例如字面量常量的解析），用 `#[allow(clippy::unwrap_used)]` 放行，理由写在提交说明里，不写注释。测试代码不受此限。
- `Mutex` 加锁使用 `lock().map_err(...)` 或 `unwrap_or_else(PoisonError::into_inner)`，不要因为锁中毒导致整个应用崩溃。
- `let _ = ...` 忽略错误只用于尽力而为的操作，例如推送事件、清理临时文件。
- 错误转换就近写 `map_err(|error| error.to_string())` 或带上下文的 `format!`，不吞掉原始错误信息。

## 平台（Windows 与 macOS）

- 做法见 [overview.md](../../../docs/architecture/overview.md)「平台层」，计划与迁移表见 [macos-port-plan.md](../../../docs/architecture/macos-port-plan.md)。
- `windows`、`windows-future`、`webview2-com`、`clipboard-win` 在 `Cargo.toml` 的 `[target.'cfg(windows)'.dependencies]` 里，只在 Windows 上编译；用到它们的代码必须在 `cfg(windows)` 下。
- 只在 Windows 上有的模块（或子模块）用 `#[cfg_attr(not(windows), path = "<名字>_unsupported.rs")]`（目录模块用 `<目录>/unsupported.rs`）换成 Mac 上的空实现：保留同样的命令名和参数、`tauri_commands!` 清单，以及其他模块用到的函数；命令用 `crate::user_error::unsupported_commands!` 生成，返回 `platform.unsupported`；开关类命令写成空函数。Windows 上的原文件不为 Mac 改动。
- 两个平台都要用的系统能力放在 `win32/` 和 `macos/` 的同名模块里，签名一致，业务代码写 `crate::platform::<模块>`。
- 只在 Windows 上用到、Mac 上因此成了「未使用」的纯函数，用 `#[cfg(any(windows, test))]` 或 `#[cfg_attr(not(windows), allow(dead_code))]`；依赖 Windows 路径、程序或 API 的测试加 `#[cfg(windows)]`。
- 写的时候就避开这类「未使用」：只给 Windows 模块用的辅助函数放进那个 `cfg(windows)` 的模块里，不放在两个平台都编译的文件中；Mac 上的空实现（`unsupported.rs`）参数照旧，但不为它定义只有 Windows 才读字段的结构体，要共用的结构体定义在两边都用得到的地方，或在空实现里加上一条的属性。
- 搬模块或依赖时，逐行核对 `cfg(target_os = "macos")` 代码的引用、可见性和没用到的 `use`，以及 `Cargo.toml` 里 `[target.'cfg(target_os = "macos")'.dependencies]` 有没有跟着搬：转到 Windows 跑的检查编不到它们，漏了会直接弄停用户在 Mac 上开着的开发版。
- 主包的测试要用内核里的函数时，用 `#[doc(hidden)] pub` 公开，不用 `#[cfg(test)]`（它在别的包的测试里不生效）；内核在测试里行为不同的地方写 `any(test, feature = "test-support")`。
- 改动后两个平台都要过 clippy：Windows 上照常跑；在 Mac 上跑 `cargo clippy --all-targets -- -D warnings` 和 `cargo test`，CI 的 `rust-macos` job 也会跑。在 Windows 上没法交叉检查 Mac（2026-11-14 试过 `--target aarch64-apple-darwin`：`objc2-exception-helper`、`aws-lc-sys` 要面向 macOS 的 C 编译器和苹果的 SDK），Mac 上的编译错误只能由 CI 的 `rust-macos` 发现。在 Mac 上交叉检查 Windows：`brew install mingw-w64`、`rustup target add x86_64-pc-windows-gnu` 后 `cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings`（只检查，不能运行测试）。

## unsafe 与 Windows API

- **`unsafe` 只能写在 `win32/`、`macos/`、`crates/fuyu-platform/src/win32/`、`crates/fuyu-platform/src/macos/` 和 `crates/sherpa-runtime` 中**，对外暴露安全函数，参数尽量用 Rust 类型（`&str`、`u32`），不让调用方传裸指针。生产代码中这些目录以外没有 `unsafe`；窗口过程实现 `win32::message_window::WindowMessages`，枚举窗口用 `win32::window::for_each_top_level_window` 的闭包。
- `wechat_reminders/source.rs` 也被 `examples/wechat_reminder_probe.rs` 和 `examples/im_notification_probe.rs` 通过 `#[path]` 编译，它只引用 `crate::win32::*`（探针里直接重导出 `fuyu_platform::win32::*`），不能引用其他业务模块。
- `unsafe` 块不写 `// SAFETY:` 注释（代码不写注释，见根目录 AGENTS.md），前置条件靠 `win32/` 对外的安全函数签名保证，有特殊前提时写进提交说明。
- 句柄、COM 对象等资源用 RAII 类型包装，在 `Drop` 中释放，不手动配对 close。
- COM 初始化与反初始化在同一线程中配对完成。
- 开机自启只使用当前用户注册表路径 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`，遵循最小权限。
- 写文件（例如 Markdown 导出）必须校验目录和文件名，禁止写入不受控的路径。
- 新增 `windows` crate feature 时只加实际需要的项，`dev-dependencies` 中同样如此。

## 状态与线程

- 全局状态（`OnceLock`、`static`）封装在所属模块内部，通过访问函数使用，不跨模块直接引用。
- 后台线程和 worker 在对应功能关闭时必须能退出或暂停；长循环要检查停止信号，不能空转轮询。
- 跨线程推送事件统一走 `AppHandle::emit` / `emit_to`，不在后台线程直接操作窗口，必要时切换到主线程执行。

## 测试

- 纯逻辑（几何计算、解析、状态机、配置合并）必须有单元测试。
- 测试模块超过 150 行时移到 `<模块>/tests.rs`，在 `mod.rs` 中通过 `#[cfg(test)] mod tests;` 引入。
- 依赖真实桌面环境（运行中的 QQ / 微信、通知权限）的测试必须标注 `#[ignore = "原因"]`，不得进入默认测试集。
- `examples/` 中的探测程序用 `cargo run --example <name>` 手动运行，用于排查兼容性问题，不放生产逻辑。

## 配置与构建

- 修改 `tauri.conf.json` 中的窗口配置时，同步检查 `capabilities/default.json`、前端 `main.tsx` 的窗口分发，以及 Rust 中的 label 常量。
- `crates/fuyu-kernel/src/agent_status/hooks/` 下的全部文件（各家的钩子脚本、statusline、opencode / pi / dsh 插件）、`src/qq_notifications/repair-qq-notification-registration.ps1`，以及仓库其他目录的 `src/desktop/ui/features/builtins.json`、`packages/plugin-base/src/client/shims/*.js`、`packages/vscode-extension/package.json` 通过 `include_str!` 编入二进制，修改后需要完整的 Rust 验证。
- clippy lint 在 `Cargo.toml` 的 `[lints.clippy]` 中声明（`unwrap_used`、`expect_used` 为 deny），测试代码的放行写在 `clippy.toml`；不要在源文件中用 `#![warn]` / `#[allow]` 重复声明这些 lint。`cargo clippy --all-targets` 保持 0 告警；个别确实无法消除的默认 lint（例如参数即 IPC 契约的命令触发 `too_many_arguments`）在该项上用带 `reason` 的 `#[expect(...)]`。
- 验证（提交前 `pnpm test:changed` 会跑改到的模块的测试，全量推 PR 前用 `pnpm mq:verify`，见根 `AGENTS.md`「验证」）：`cargo test --manifest-path src/desktop/tauri/Cargo.toml` + `pnpm build:exe`。涉及窗口、托盘、注册表行为的改动，在风险需要时请用户在 `pnpm tauri dev` 里手动检查折叠态、展开态、贴边收起和托盘隐藏。
- 成功生成 release 可执行文件后，桌面快捷方式按根目录规则处理（默认不动）。
