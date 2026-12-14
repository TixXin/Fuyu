# 伴生二进制和运行时（E119.15）

> 状态：**已实现**（E119.15，#1919，已归档；2026-12-11 定方案）。用户 2026-12-10 定（[调研](../../research/plugin/plugin-developer-gap-analysis.md) 第七节第 2 点、5.3 节）：市场放开二进制，但必须**在清单里声明、固定哈希，来源证明指向插件自己的仓库**。本文是实现计划和协议，做完后保留作为参考。

## 为什么

本地工具桥接类插件（转码、OCR、本地模型、命令行工具的图形界面）要跑一个可执行程序。现在包里禁带可执行文件和 `.node`（[package.md](../../plugins/package.md#包里不能有的)），市场规则也写死不收（[market-rules.md](../../plugins/market-rules.md)），这类插件只能叫用户自己装工具、插件用 `child_process` 去找，审核看不到跑的是什么。

禁带二进制是为了「审过的源码」和「跑起来的东西」对得上。这里换一种办法达到同一个目标：二进制**不进插件包**，清单写明从哪下载、每个平台的 sha256；浮屿按哈希下载、核对后才跑；市场 CI 用 GitHub 的 artifact attestation 核对它是插件自己的仓库在哪个提交上构建出来的。

## 清单：`fuyu.binaries`

```json
"fuyu": {
  "experimental": ["process"],
  "inject": { "required": ["process"] },
  "binaries": {
    "ffmpeg": {
      "source": "https://github.com/someone/fuyu-ffmpeg/releases/download/bin-7.1.0/",
      "license": "GPL-3.0-or-later",
      "targets": {
        "win32-x64": { "file": "ffmpeg-win32-x64.zip", "sha256": "<64 位小写十六进制>", "path": "ffmpeg.exe" },
        "darwin-arm64": { "file": "ffmpeg-darwin-arm64.tar.gz", "sha256": "…", "path": "ffmpeg" },
        "linux-x64": { "file": "ffmpeg-linux-x64", "sha256": "…" }
      }
    }
  }
}
```

| 字段 | 规则 |
|---|---|
| 名字（键） | `^[a-z][a-z0-9-]{0,31}$`；`ctx.process.run` 用它；不能和运行时同名（`python`） |
| `source` | 必填。`https://github.com/<所有者>/<仓库>/releases/download/<标签>/`，以 `/` 结尾；`<所有者>/<仓库>` 必须和 `package.json` 的 `repository` 是同一个仓库（不区分大小写）。所以第三方的程序（比如 FFmpeg）也要由插件仓库自己的工作流重新发布一份：工作流按固定哈希下载上游、或从源码构建，再 attest 并上传。 |
| `license` | 必填，SPDX 标识，就是这个程序本身的许可证（可以和插件的不同） |
| `targets` | 必填，至少一项。键是 `<系统>-<架构>`：`win32-x64`、`win32-arm64`、`darwin-arm64`、`darwin-x64`、`linux-x64`、`linux-arm64`（Node 的 `process.platform`-`process.arch`） |
| `targets.*.file` | 必填，Release 里的文件名（只能是一段，不带 `/`）；下载地址是 `source + file` |
| `targets.*.sha256` | 必填，下载下来的那个文件（压缩包就是压缩包）的 sha256，64 位小写十六进制 |
| `targets.*.path` | `file` 是压缩包（`.zip`、`.tar.gz`、`.tgz`）时必填：要的程序在包里的相对路径；不是压缩包时不能写 |

- 一个插件最多 8 个二进制；单个下载文件最大 256 MB。
- `fuyu.platforms` 写了的系统，`targets` 里没有那个系统的任何一项时，`check` 给警告：插件在那个系统上装得上，但 `run` 会失败。
- 第一版 `ctx.process` 是**实验接口**（`fuyu.experimental: ["process"]`）：市场不收，装好的插件（市场和手动安装）按 `allowExperimental: false` 读清单，写了它就载入不了，所以转正前只有开发模式（`fuyu-plugin dev`）和内置插件能用。市场规则修订（见下文）由用户确认合入后再转正，转正时删掉这一条和 `process-experimental`。

## 下载和存放

- 位置：`<浮屿数据目录>/plugins-v3/bin/<sha256>/<名字>`（Windows 上 `<名字>.exe`）。目录名是**下载文件**的 sha256，所以两个插件声明同一个文件就共用同一份。程序的文件名取 `path`（压缩包）或 `file` 的最后一段，Windows 上补 `.exe`；同一个压缩包里的两个程序（比如 `ffmpeg` 和 `ffprobe`）在同一个目录里。每个程序旁边写一个 `<文件名>.fuyu.json`（下载地址、哪个文件、解压出的路径、程序本身的 sha256），供诊断用。
- 谁下：插件宿主（Node）在插件条目载入时后台检查，本平台的那一项缺了就下载；`ctx.process.run` 碰到还没下好的会等这次下载（下载时间不算进 `timeoutMs`）。市场安装后插件马上载入，所以等同于「安装时下载」。几个插件同时要同一个哈希，只下一次。
- 怎么下：用宿主的 `fetch`（走浮屿的代理设置），不算进插件自己的联网记录；先写临时目录，边下边算 sha256，对不上就删掉报错，对上了再解压、改名到正式目录（原子替换）。macOS、Linux 上 `chmod 0755`。
- 压缩包只取 `path` 那一个文件，不解压别的；`path` 不能带 `..`、绝对路径、符号链接。
- 清理：宿主启动后，`bin/` 下没有任何已装插件引用的目录删掉（启动后延迟做，失败忽略）。
- 失败：下载失败、哈希不对、包里没有 `path` → 这个二进制标成不可用，`run` 报 `binary-unavailable`（带原因），插件页的状态里显示；下次 `run` 或宿主重启时重试，同一次宿主运行里两次重试间隔至少 1 分钟。

## 来源证明（artifact attestation）

- 作者的 Release 工作流用 [`actions/attest-build-provenance`](https://github.com/actions/attest-build-provenance) 给每个上传的文件签出处证明（Sigstore，证书里写着仓库、提交号、工作流）。
- **市场 CI**（`TixXin/fuyu-plugins` 的 `v3-build`）对清单里每个 `targets.*` 下载文件、核对 sha256，再 `gh attestation verify <文件> --repo <插件仓库> --format json`：
  - 证书的 `sourceRepositoryURI` 必须是插件的仓库；
  - 记下 `sourceRepositoryDigest`（构建它的提交号）和 `buildSignerURI`（哪个工作流），写进审核报告；
  - 这个提交必须是插件这次提交号本身或它的祖先（`GET /repos/<仓库>/compare/<二进制提交>...<插件提交>` 的 `status` 是 `ahead` 或 `identical`），这样审核的人能在同一份源码里读到构建它的工作流。
  - 没有证明、仓库不对、提交不在插件历史里 → 检查失败（不是分档，直接不能上架）。
- **浮屿那边不验证 Sigstore**：市场构建出的 `.fuyu` 由市场签名，包里的 `package.json` 写死了 sha256，浮屿只要核对哈希，信任链就从市场签名接到了二进制。手动安装的插件没有这一层，见下文「受限宿主」。

## `ctx.process`

```ts
interface ProcessApi {
  run(name: string, args?: string[], options?: ProcessRunOptions): Promise<ProcessRunResult>;
  status(name: string): ProcessBinaryStatus;
}
interface ProcessRunOptions {
  cwd?: string;               // 默认插件的数据目录
  env?: Record<string, string>;
  timeoutMs?: number;         // 默认 60 秒，最长 30 分钟；超时先结束进程树，再返回 timedOut
  stdin?: string | Uint8Array;
  signal?: AbortSignal;       // 中止时结束进程树，返回 aborted
  encoding?: "utf8" | "base64"; // stdout / stderr 的编码，默认 utf8
}
interface ProcessRunResult {
  code: number | null; signal: string | null;
  stdout: string; stderr: string;
  timedOut: boolean; aborted: boolean; truncated: boolean; // 每路输出最多留 16 MB，超出截掉并置 truncated
  durationMs: number;
}
type ProcessBinaryStatus = { state: "ready" | "downloading" | "missing" | "failed" | "unsupported"; reason?: string };
```

- `name` 只能是 `fuyu.binaries` 里声明过的名字，或 `fuyu.runtimes` 里声明过的运行时（`python`）。别的名字报 `binary-undeclared`；本平台没有这一项报 `binary-unsupported`。
- 不经过 shell（`shell: false`，Windows 上 `windowsHide: true`），参数按数组原样交给程序。参数必须全是字符串，最多 1024 个、合计 256 KB。
- 环境变量不继承宿主的全部：只带 `PATH`、`SystemRoot`、`TEMP`/`TMP`/`TMPDIR`、`HOME`/`USERPROFILE`、`LANG`/`LC_ALL`，再叠上 `env`。
- 一个插件同时最多 4 个进程，多的报 `too-many-processes`；插件停用时它起的进程全部结束。
- 子进程在宿主的作业对象 / 进程组里（`plugin_kernel/containment.rs`），宿主退出时一起退出。
- 错误码（`ServiceError.code`）：`binary-undeclared`、`binary-unsupported`、`binary-unavailable`、`too-many-processes`、`bad-arguments`、`restricted`、`experimental-required`。

### 访问记录

每次 `run` 都记进插件的访问记录（`access.json`，`programs` 一类），不管有没有开 `--permission-audit`：名字是 `bin:<名字>`（运行时是 `runtime:python`），细节是参数的形状：每个参数是绝对路径的换成 `<path>`，合起来截到 120 个字符，同一个二进制最多记 50 种。插件详情的「访问记录」照常显示，新版本里第一次出现的会标「新」。

## 受限宿主（手动安装的插件）

手动安装、还没「信任它」的插件跑在受限宿主里，`ctx.process` 和 `ctx.secrets` 等一样不可用（访问时报 `restricted`），也**不下载**它声明的二进制。用户在插件页选「信任它」之后插件移到主宿主，才下载、才能跑。浮屿不为手动安装的插件验证来源证明：信任它就是用户自己担保。

## `fuyu.runtimes`：第一版只做 Python

```json
"runtimes": { "python": { "version": ">=3.11", "requirements": "python/requirements.txt" } }
```

- `version`：`>=3.11`、`==3.12`、`~=3.12` 或 `3.12` 这样的写法，只认 3.x。
- `requirements`：可选，包里的相对路径。每个依赖都要钉版本并带 `--hash=sha256:…`（`pip-compile --generate-hashes` 或 `uv pip compile --generate-hashes` 生成），安装时用 `--require-hashes --only-binary :all:`：带不了哈希的依赖（git、本地路径）不收，也不收只有源码包的依赖（装源码包要在用户电脑上跑它的构建脚本）。`check` 报 `runtime-requirements`。
- 浮屿自己钉一个 uv 版本（现在是 0.13.14，每个平台的下载地址和 sha256 写在 `packages/plugin-base/src/app/process/python.mjs`，升级时一起换），用 `UV_PYTHON_PREFERENCE=only-managed`、`UV_NO_CONFIG=1`，不碰用户自己装的 Python 和 uv 配置；下到 `plugins-v3/bin/<sha256>/uv`；Python 解释器装在 `plugins-v3/runtimes/python/`（`UV_PYTHON_INSTALL_DIR`），各插件共用；每个插件一个虚拟环境 `plugins-v3/runtimes/venvs/<插件目录名>/<requirements 的 sha256 前 16 位>/`，requirements 变了换目录，旧的删掉。
- `ctx.process.run("python", ["-m", "mytool", …])` 用这个虚拟环境的解释器；插件自己的 `.py` 文件放在包里（它们是源码，不是可执行文件），路径用 `fileURLToPath(new URL("../python/main.py", import.meta.url))` 算。
- 准备环境（装 uv、装 Python、建虚拟环境、装依赖）在插件载入后后台做，`status("python")` 看进度；第一版不显示下载进度条，插件页状态里写「正在准备 Python 环境」。
- Node 已经有了（宿主自己就是 Node），不做 Node 运行时；别的语言以后按需要加。

## 检查码

清单校验（`@fuyu/plugin-manifest`，`fuyu-plugin check`、打包、安装都会报），写进 [errors.md](../../plugins/errors.md)：

| 码 | 级别 | 什么时候 |
|---|---|---|
| `binary-name` | 错误 | 名字不合规，或和运行时同名 |
| `binary-source` | 错误 | `source` 不是 `https://github.com/<仓库>/releases/download/<标签>/`，或仓库和 `repository` 不是同一个 |
| `binary-target` | 错误 | 不认识的 `<系统>-<架构>`，或 `targets` 为空 |
| `binary-sha256` | 错误 | 不是 64 位小写十六进制 |
| `binary-path` | 错误 | `file` 带 `/`；压缩包没写 `path`；不是压缩包却写了 `path`；`path` 不规矩 |
| `binary-platform` | 警告 | `fuyu.platforms` 里的系统在 `targets` 里一项都没有 |
| `runtime` | 错误 | 不认识的运行时，或 `version` 写法不对 |
| `runtime-requirements` | 错误 | `requirements` 路径不规矩、不存在（`check` 读源码目录时），或有依赖没钉版本、没带哈希 |

`fuyu-plugin check` 另加（读源码）：

| 码 | 级别 | 什么时候 |
|---|---|---|
| `process-experimental` | 错误 | 写了 `fuyu.binaries` 或 `fuyu.runtimes`（或源码用了 `ctx.process`），`fuyu.experimental` 里没有 `process` |
| `process-inject` | 错误 | 源码用了 `ctx.process`，`fuyu.inject` 里没有 `process` |
| `process-undeclared` | 错误 | 源码用了 `ctx.process`，清单里一个二进制、运行时都没声明 |
| `process-unused` | 警告 | 声明了二进制或运行时，源码里没有 `process.run` |

包内容的检查（`executable`、`native`）不变：二进制依旧不能进包。

## 审核

- `@fuyu/plugin-review` 把 `fuyu.binaries` 和 `fuyu.runtimes` 收进清单事实：新增的二进制、换了 `source` 或某个平台的 sha256、新增运行时、`requirements` 变了，都是黄档，报告里列出名字、许可证、每个平台的文件和哈希。
- 市场 CI 另加来源证明那一节（见上），结果进报告的「二进制」表：平台、文件、sha256、构建提交、工作流。
- 「审核看什么」（[review.md](../../plugins/review.md)）加一条：读构建二进制的那个工作流，确认它下载的上游有固定哈希或从源码构建。

## 市场规则修订（要用户确认）

[market-rules.md](../../plugins/market-rules.md)「不带未声明、未固定哈希的可执行程序」那一条改成：**不带未声明、未固定哈希的可执行程序**。包里照旧不能有可执行文件和 `.node`；要用自己的程序，在 `fuyu.binaries` 里声明，由插件仓库自己的 Release 发布并带 artifact attestation。`fuyu-plugins` 仓库那边的规则文本和审核 CI 改动以补丁的形式准备好，由统筹会话问过用户后交给推手开 PR。

## 步骤

| 步 | 内容 | 提交 |
|---|---|---|
| 1 | 本方案 | 单独提交 |
| 2 | 定义：清单字段和校验、`ctx.process` 类型、`INTERFACES` 的 `process`、检查码和 `errors.md` | 单独先合入（公共定义） |
| 3 | 宿主：下载和校验、`ctx.process.run`、访问记录、受限宿主不可用、清理；Python 运行时 | 宿主一个提交，运行时一个提交 |
| 4 | 本仓库文档：`package.md`、`market-rules.md`、`review.md`、`services-and-slots.md`；`plugin-review` 的二进制事实 | |
| 5 | `fuyu-plugins` 补丁：市场规则文本、`v3-build` 的来源证明核对、`tools.json` 换到带新审核的提交 | 只导出补丁 |
| 6 | 示例 | |

## 以后再说

- 流式输出（`spawn` 一样边跑边读 stdout、进度回调）：第一版只有 `run`，转码这类长任务靠 `timeoutMs` 和 `signal`。
- 下载进度条、插件页的「二进制」一栏。
- Node 以外更多运行时。
- 手动安装的插件按来源证明自动放行。
