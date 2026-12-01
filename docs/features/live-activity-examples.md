# 实时活动接入示例

三个现成的脚本，把编译、下载、CI 的进度放到岛上。都用随安装包带的 `fuyu activity` 命令（见 [local-api.md](local-api.md)「命令行」），它自己读端口和令牌。先在 设置 → 本机接口 打开本机接口和「允许实时活动」。

脚本里的 `FUYU` 是 `fuyu` 命令的完整路径，设置 → 本机接口 →「给 AI 工具用（MCP）」第一行可以复制：

| 系统 | 默认位置 |
|---|---|
| Windows | `%LOCALAPPDATA%\Fuyu\bin\fuyu.exe`（装到别处时是那里的 `bin\fuyu.exe`） |
| macOS | `/Applications/Fuyu.app/Contents/MacOS/fuyu-cli` |

```bash
export FUYU="/Applications/Fuyu.app/Contents/MacOS/fuyu-cli"
```

下面的脚本是 bash，Windows 上在 Git Bash 或 WSL 里跑（WSL 里要用 `fuyu.exe` 的 Windows 路径，例如 `/mnt/c/Users/<你>/AppData/Local/Fuyu/bin/fuyu.exe`）。

每个来源每分钟最多 300 次更新，所以脚本只在百分比变了的时候才更新。

## Rust 编译：按 crate 数估进度

`cargo build --message-format=json-render-diagnostics` 每编完一个 crate 打一行 `compiler-artifact`，拿它和依赖总数比。依赖总数取 `cargo metadata` 里的包数，只是估计（同一个包可能编几次，构建脚本也算一项），所以进度最多到 99%，编完才到 100%。编译失败时岛上停在「失败」，带一个「看日志」按钮。

```bash
#!/usr/bin/env bash
FUYU=${FUYU:-fuyu}
ID="cargo-$$"
total=$(cargo metadata --format-version 1 2>/dev/null | jq '.packages | length')
total=${total:-1}
log=$(mktemp)
"$FUYU" activity start "$ID" --source cargo --name Cargo --icon build --title "编译 $(basename "$PWD")" --progress 0
cargo build --message-format=json-render-diagnostics "$@" 2>"$log" | {
  built=0
  last=-1
  while IFS= read -r line; do
    case "$line" in
      *'"reason":"compiler-artifact"'*)
        built=$((built + 1))
        percent=$((built * 100 / total))
        [ "$percent" -gt 99 ] && percent=99
        if [ "$percent" -ne "$last" ]; then
          last=$percent
          "$FUYU" activity update "$ID" --progress "$percent%" --body "$built / 约 $total 个 crate"
        fi
        ;;
    esac
  done
}
status=${PIPESTATUS[0]}
if [ "$status" -eq 0 ]; then
  "$FUYU" activity end "$ID" --title "编译完成"
else
  "$FUYU" activity update "$ID" --state waiting --title "编译失败" --body "$(grep -m1 '^error' "$log")" --button log=看日志 --button close=关掉
  if [ "$("$FUYU" activity wait "$ID" --timeout 600)" = log ]; then
    ${PAGER:-less} "$log"
  fi
  "$FUYU" activity end "$ID" --failed
fi
cat "$log" >&2
rm -f "$log"
exit "$status"
```

存成 `cargo-island`，`chmod +x` 后用 `cargo-island --release` 代替 `cargo build --release`。

## aria2：下载进度

`aria2c` 每秒（`--summary-interval=1`）打一行摘要，形如 `[#2089b0 12MiB/33MiB(36%) CN:4 DL:5.1MiB ETA:4s]`，从里面取百分比。下载中带一个「取消」按钮，点了就停掉 `aria2c`。

```bash
#!/usr/bin/env bash
FUYU=${FUYU:-fuyu}
URL=$1
ID="aria2-$$"
name=$(basename "${URL%%\?*}")
"$FUYU" activity start "$ID" --source aria2 --name aria2 --icon download --title "下载 $name" --button cancel=取消
fifo=$(mktemp -u)
mkfifo "$fifo"
aria2c --summary-interval=1 --show-console-readout=false --console-log-level=warn "$URL" >"$fifo" 2>&1 &
aria=$!
{ [ "$("$FUYU" activity wait "$ID" --timeout 86400)" = cancel ] && kill "$aria"; } 2>/dev/null &
last=-1
while IFS= read -r line; do
  percent=$(printf '%s' "$line" | sed -n 's/.*(\([0-9]\{1,3\}\)%).*/\1/p')
  if [ -n "$percent" ] && [ "$percent" -ne "$last" ]; then
    last=$percent
    "$FUYU" activity update "$ID" --progress "$percent%" --body "$line"
  fi
done <"$fifo"
wait "$aria"
status=$?
rm -f "$fifo"
if [ "$status" -eq 0 ]; then
  "$FUYU" activity end "$ID" --title "已下载 $name"
else
  "$FUYU" activity end "$ID" --failed --title "没下完 $name"
fi
exit "$status"
```

活动一结束，等按钮的 `fuyu activity wait` 就返回，后台那一行自己退出。

## GitHub Actions：在自己电脑上看 CI

CI 跑在 GitHub 的机器上，连不到你电脑上的岛。最简单的做法是在自己电脑上用 [GitHub CLI](https://cli.github.com/) 盯着这次运行：进度是已经跑完的 job 占的比例，失败时岛上出「查看」「重跑失败的」两个按钮。

```bash
#!/usr/bin/env bash
FUYU=${FUYU:-fuyu}
RUN=${1:-$(gh run list --limit 1 --json databaseId --jq '.[0].databaseId')}
ID="gh-run-$RUN"
title=$(gh run view "$RUN" --json displayTitle --jq .displayTitle)
"$FUYU" activity start "$ID" --source github --name "GitHub Actions" --icon test --title "$title"
last=-1
while :; do
  read -r status conclusion finished total < <(gh run view "$RUN" --json status,conclusion,jobs \
    --jq '[.status, (.conclusion // "-"), ([.jobs[] | select(.status == "completed")] | length), (.jobs | length)] | @tsv')
  if [ "$status" = completed ]; then
    break
  fi
  [ "$total" -gt 0 ] && percent=$((finished * 100 / total)) || percent=0
  if [ "$percent" -ne "$last" ]; then
    last=$percent
    "$FUYU" activity update "$ID" --progress "$percent%" --body "$finished / $total 个 job 跑完"
  fi
  sleep 15
done
if [ "$conclusion" = success ]; then
  "$FUYU" activity end "$ID" --title "CI 通过：$title"
  exit 0
fi
"$FUYU" activity update "$ID" --state waiting --title "CI $conclusion：$title" --button open=查看 --button rerun=重跑失败的
case $("$FUYU" activity wait "$ID" --timeout 1800) in
  open) gh run view "$RUN" --web ;;
  rerun) gh run rerun "$RUN" --failed ;;
esac
"$FUYU" activity end "$ID" --failed
```

`gh run watch` 也能等，但它不给进度；这个脚本每 15 秒查一次，GitHub 的接口限额够用。

要让 CI 自己往岛上推，有两种办法：

- **自托管 runner 装在这台电脑上**：job 里直接调 `fuyu`，它读的就是这台电脑的 `local-api.json`：

  ```yaml
  jobs:
    build:
      runs-on: self-hosted
      env:
        FUYU: /Applications/Fuyu.app/Contents/MacOS/fuyu-cli
      defaults:
        run:
          shell: bash
      steps:
        - run: '"$FUYU" activity start "ci-${{ github.run_id }}" --source ci --title "${{ github.workflow }}" --icon build'
        - run: make test
        - if: success()
          run: '"$FUYU" activity end "ci-${{ github.run_id }}"'
        - if: failure()
          run: '"$FUYU" activity end "ci-${{ github.run_id }}" --failed'
  ```

- **云上的 runner 经 SSH 反向隧道**：runner 先 `ssh -N -R 39271:127.0.0.1:39271 你的电脑` 把本机接口转过去，再用 `curl` 带令牌调 `/v1/activities`（令牌放进仓库的 Secrets，不要写进工作流文件）。这条路要你的电脑能被 runner 连上，一般只在有固定地址的机器上用。
