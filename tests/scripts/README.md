# tests/scripts

仓库自己的脚本的单测，`node:test`，文件名 `<脚本名>.test.mjs`，和 `scripts/` 下的脚本一一对应：

- 发布与版本：`release-*`、`check-release-notes`。
- 合并队列：`mq-*`、`land-*`、`heavy-*`（重任务转远程）。
- 回归页的运行器：`run-regression`、`regression-*`、`test-changed`。
- 各项检查：`check-*`（颜色、动效、CSS、密钥字段、行数、文档链接、文档超龄…）。
- 门禁和 CI：`gate`、`ci-*`。
- 任务系统：`tasks*`、`task-*`。
- 其余按脚本名对应：插件打包与市场（`plugin*`）、调度守护进程（`orchestrator*`）、进度报告（`progress*`）、README 贡献者（`readme*`）等。

## 约定

- 要在临时仓库里跑 git 的测试，开头先去掉环境里的 `GIT_*` 变量，并确认 git 指向临时仓库。
- 测试夹具里的路径是虚构的就保持虚构，不要为了和真实目录一致去改。
- 跑单个文件：`pnpm heavy -- node --test tests/scripts/<文件>.test.mjs`。
- 若沙箱禁止派生子进程，`node --test` 加 `--test-isolation=none`。
