# tests/scripts

仓库自己的脚本的单测，`node:test`，文件名 `<脚本名>.test.mjs`，和 `scripts/` 下的脚本一一对应，按领域分子文件夹：

| 文件夹 | 放什么 |
|---|---|
| `release/` | 发布与版本：`release-*`、`readme-*`（贡献者、README 图） |
| `mq/` | 合并队列和门禁：`mq-*`、`land-*`、`heavy-*`（重任务转远程）、`gate`、`safety-gate`、`ci-*`、`dev-integrity` |
| `regression/` | 回归页运行器和选页：`run-regression`、`regression-*`、`test-changed`、`island-lab`、`perf-memory` |
| `check/` | 各项检查：`check-*`（颜色、动效、CSS、密钥字段、行数、文档超龄…）、`host-lint`、`gen-rust-types`、`cordis-export` |
| `plugin/` | 插件打包、文档站、市场、第 3 版构建：`plugin*`、`plugins-v3-*`、`pack-npm-sdk`、`publish-official` |
| `tasks/` | 任务系统和进度：`tasks`、`task-*`、`issues*`、`orchestrator*`、`progress*`、`fuyu-cli` |
| `build/` | 打包与本机环境：`build-*`、`windows-*`、`mac-*`、签名、NSIS/MSIX、`vite-watch`、`prune-build-cache` |

新测试放进名字对得上的文件夹；对不上就放 `build/`，别新建 `misc/`。

## 约定

- 仓库根路径从测试文件往上数三层（`../../..`），别写两层。
- 要在临时仓库里跑 git 的测试，开头先去掉环境里的 `GIT_*` 变量，并确认 git 指向临时仓库。
- 测试夹具里的路径是虚构的就保持虚构，不要为了和真实目录一致去改。
- 跑单个文件：`pnpm heavy -- node --test tests/scripts/<领域>/<文件>.test.mjs`。
- 若沙箱禁止派生子进程，`node --test` 加 `--test-isolation=none`。
