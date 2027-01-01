# 打包

Windows 安装程序、便携包和 Mac 应用都不带插件和 Node。启动时也不扫描安装目录里旧的 `bundled/`。已经安装的插件和开关留在数据目录里。

`first.json` 列出引导中可以选的插件和跳过引导时要下载的默认插件。旧版默认开的 23 项按功能拆分或合并。主题和桌面画布由主程序提供，不下载。插件包从市场获取。选「先用空岛」不会下载。

默认名单按旧版的开关分组。同一个插件只装一次。一个插件接了好几项功能时，`settings` 记下其中默认关着的选项。只在跳过引导后给新装的插件补上，已有的设置不改。

`changes` 每条写版本号、中文、英文。升级只显示上次看过的版本之后、本版及以前的内容。

`bundled.json` 只供 `scripts/next/dev.mjs` 编开发版插件。调试时可用 `FUYU_NEXT_PLUGINS` 指定要试的目录。

两个系统共用的步骤和两种身份的名字在 `package.mjs`，各自的在 `windows/`、`mac/`。

## 包里不带本机路径

编译时把用户目录、cargo 和 rustup 目录、仓库、构建目录换成固定的假名（`paths.mjs`），主程序和命令行都管；装包前再把要进包的每个文件搜一遍，还搜得到就不出包。`--app`、`--cli`、`--adapter` 给的现成东西同样要过这一关。

## 出 Windows 包

```powershell
pnpm heavy -- node src/fuyu/app/packaging/windows/build.mjs
```

打的是已提交的代码：默认 `HEAD`，`--commit <提交>` 换一个，工作区里没提交的改动不进包。`--identity dev|next|release` 选身份，默认 `dev`；`--target-dir`、`--out` 改构建和产出位置。出来两样：安装程序和便携版压缩包，只出包，不安装。文件名带版本、日期和提交号；产出目录里每样只留这次和上一份。

三种身份：`dev` 是开发包；`next` 是和旧版并存的首发版，装机名 Fuyu Next、界面显示 Fuyu，数据和更新地址单独一套，不读旧版数据，不接管 `fuyu://`；`release` 留给以后替换旧版。下表里没写 `next` 的，行为同 `dev`。

| | `dev` | `next` | `release` |
|---|---|---|---|
| 名字 | Fuyu Dev | Fuyu Next | Fuyu |
| 标识 | `com.tixxin.fuyu-next.dev` | `com.tixxin.fuyu-next` | `com.tixxin.fuyu` |
| 主程序 | `fuyu-dev.exe` | `fuyu-next.exe` | `fuyu.exe` |
| 装的时候清旧版留下的 `plugins-v3\`、`bin\*.old` | 不清 | 不清 | 清 |
| `.fuyu` | 只进「打开方式」候选，卸载时收回 | 同 `dev` | 设成默认，沿用旧版的登记名 |
| 更新地址 | 不检查 | GitHub 的 `next-channel`、`next-beta-channel`，版本标签 `next-v<版本>` | 旧版的地址 |

`dev` 和 `next` 的主程序改名，是因为安装程序按进程名找「正在运行的自己」，同名会碰到装着的浮屿。两种身份的 `bin\fuyu.exe` 都是命令行，`fuyu relay` 用它。

## 出 Mac 包

```bash
FUYU_HEAVY_REMOTE=off pnpm heavy -- node src/fuyu/app/packaging/mac/build.mjs
```

只能在 Apple 芯片的 Mac 上跑。`--identity`、`--commit`、`--target-dir`、`--out` 和 Windows 那份一样。出来的是一个文件夹，名字带版本、日期和提交号，里面是 `Fuyu Next.app` 或 `Fuyu.app`；只留这次和上一份。只出包，不签名，不启动，不放进「应用程序」。

- 默认产出在 `src/fuyu/app/target/package/dist/`。`release` 身份的包和装着的浮屿同一个标识，别双击，也别留在硬盘上：系统见到它，`fuyu://` 就可能打开错的那个。脚本跑完不管成没成都清掉 `target/package/stage/`，不会另外留一份；中途被强行停掉的除外，再跑一次就清。
- `--app <主程序>`、`--cli <命令行>` 用编好的，不再编；`--adapter <MediaRemoteAdapter.framework>` 用现成的。三样都给就不碰 cargo，几秒钟出一个包。给的东西和 `--out` 都不能放在构建目录的 `stage/`、`source/`、`export/` 里，那三个每次都会清。
- 用了这三样里的任何一样，名字最后就多 `-handmade`：里面的东西不一定出自那个提交，不能冒充它。这种包自己留两份，不顶掉正经打的。
- 主程序和命令行编的时候就定了身份：主程序的数据目录、密码、开机自启都跟着它走，命令行照它找 `local-api.json`。所以给的主程序或命令行和 `--identity` 对不上就不打。
- `MediaRemoteAdapter.framework` 由 `scripts/macos/mediaremote-adapter.mjs` 备好：第一次会从 GitHub 下源码、编译、做一次本机签名（不用证书），以后直接用。
- 出完会自己查：清单和文字 `plutil -lint` 过，该有的文件都在，多出来的不收，`Contents/MacOS` 里只有两个能跑的程序。

| | `dev` | `next` | `release` |
|---|---|---|---|
| 应用文件名 | Fuyu Dev | Fuyu Next | Fuyu |
| 显示的名字 | Fuyu Dev / 浮屿 Dev | Fuyu / 浮屿 | Fuyu / 浮屿 |
| 标识 | `com.tixxin.fuyu-next.dev` | `com.tixxin.fuyu-next` | `com.tixxin.fuyu` |
| 主程序 | `Contents/MacOS/fuyu-dev` | `Contents/MacOS/fuyu-next` | `Contents/MacOS/fuyu` |
| `fuyu://` | 不登记 | 不登记 | 登记 |
| `.fuyu` | 只进「打开方式」候选 | 同 `dev` | 设成默认 |
| `.fuyuaction` | 不登记 | 不登记 | 登记，归浮屿 |

| 东西 | 放在 `Contents/` 的哪里 |
|---|---|
| 命令行 | `MacOS/fuyu-cli`，路径写在别人的 AI 工具配置里，不能变 |
| 图标、两种语言的名字和授权说明 | `Resources/icon.icns`、`Resources/{en,zh-Hans}.lproj/InfoPlist.strings` |
| 读「正在播放」的部件 | `Frameworks/MediaRemoteAdapter.framework` |

程序那头在 `src/fuyu/app/fuyu/src/bundled.rs` 找这些位置，两边要一起改。

### 签名、公证、磁盘映像

步骤写在 `mac/finish.mjs`，**默认一步都不做，也还没真跑过一次**。要做时加参数，按这个顺序，全过了才放进产出目录，哪步失败都不动那里原来的包：

| 参数 | 做什么 | 要什么 |
|---|---|---|
| `--sign "<证书名>"` | 从里到外签：部件、命令行、整个应用（带加固运行时和 `mac/identity.mjs` 里的权限），再验一遍；给空的会报错，不会当成没要签名 | 钥匙串里有 Developer ID Application 证书；第一次用会弹钥匙串框 |
| `--notarize` | 压成 zip 送苹果，过了把凭证钉在应用上；有映像就再送一次映像 | 先有 `--sign`；环境变量 `APPLE_API_KEY_PATH`、`APPLE_API_KEY`、`APPLE_API_ISSUER`，要联网，一次几分钟到几十分钟 |
| `--dmg` | `hdiutil` 做一个 `.dmg`，里面是应用和「应用程序」的替身 | 做的时候会挂一下磁盘，最好没人在用这台 Mac |

`--sign -` 不用证书，不碰钥匙串，只给这一份包做本机签名。要在真机上试授权、通知，至少做到这一步。

不签名的包里只有链接器给两个程序的临时签名，整个包 `codesign --verify` 不通过（清单和文字没封进去）。它跑得起来，但系统认不准它是谁：开机自启按苹果的说法要正经签名；屏幕录制这类授权没有证书就只认这一份程序，换一次包要重新点。

### 正式发 Mac 版前还缺

- 上面三步真跑一次，再看 `codesign -dvv`、`spctl -a -vv`、`xcrun stapler validate`。`notarytool` 说「不通过」时自己不报错，靠后面钉凭证那步失败来发现。
- 旧版更新器要的 `Fuyu_<版本>_aarch64.app.tar.gz`，包里顶层是 `Fuyu.app`，加更新密钥签的 `.sig`，并写进 `latest.json`。旧版怎么做在 `scripts/release/mac-build.mjs`、`scripts/release/mac-local.mjs`。
- 主程序还不处理 `fuyu://` 和 `.fuyuaction`：登记了，点了会打开浮屿，但没有下文。
- `.dmg` 没有背景图，图标没有排位置。

## 安装模板

`windows/installer.nsi` 抄自旧版的 `src/desktop/tauri/windows/installer.nsi`（Tauri CLI 2.12.4 的模板加浮屿的改动），去掉注释，改了两处：快捷方式名可以从外面给；卸载时的 `--uninstall-cleanup` 要定义了 `FUYU_UNINSTALL_CLEANUP` 才跑（已在 `hooks.nsh` 中打开）。`/P` `/UPDATE` `/R` `/ARGS` 没动。

## 发 Fuyu Next

```bash
pnpm release:next --plan
```

在装着更新签名钥匙的那台机器上跑。先改版本号（两个 `Cargo.toml`），写 `docs/releases/next/v<版本>.md`，合进 `main`。

| 参数 | 做什么 |
|---|---|
| `--plan` | 只查版本、说明和通道，打印要发什么，什么都不动 |
| `--no-publish` | 在 GitHub 上编好、拿回来签名，停在发布前 |
| `--revision <提交>` | 默认 `origin/main` |
| `--run <编号>` | 用已经跑完的那次构建，不重新编 |
| 不带参数 | 编、签、发 |

`release-next.yml` 只编包和做苹果签名、公证；更新签名在本机做，钥匙不上传。发布位置是 `next-v<版本>`，更新清单放在 `next-channel`（正式版）和 `next-beta-channel`。这几个全部标成预发布，这样永远不会变成仓库的「最新版」，旧版的更新地址和下载页不受影响。版本号带 `-` 的只进测试通道。

工作流要先合进 `main` 才能启动。启动检查和两版并行安装在真机上做，流水线里没有。

## 发原生页面的小程序

画插件原生页面的 `fuyu-page`（`src/fuyu/page/`）单独发版，不跟主程序绑在一起。第一次公开发布要先问用户。

```bash
pnpm release:next-page --plan
```

1. 改 `src/fuyu/page/Cargo.toml` 的版本号，合进 `main`。管道里的消息改得两边不兼容，或者换了 NSH 的版本时，`src/fuyu/page/src/talk.rs` 和 `src/fuyu/app/market/src/page.rs` 里的 `PROTOCOL` 一起加一，对不上脚本不发。
2. 不带参数跑：`release-next-page.yml` 在 GitHub 上编两个系统的包，Mac 的签名并公证；拿回来查格式、大小和 SHA-256；发成 `next-page-v<版本>`，标成预发布。`--no-publish` 停在发布前，`--revision`、`--run` 同上，`--from <文件夹>` 用现成的包。
3. 脚本把新版的大小和 SHA-256 写进 `src/fuyu/app/market/src/page/pins.json`，上一版留着给人退回。提交它，**下一个 Fuyu Next 版本才会去下这一版**。

只在本机出一个包看看：`FUYU_HEAVY_REMOTE=off pnpm heavy -- node src/fuyu/app/packaging/page/build.mjs --out <文件夹>`，打的是已提交的代码，Mac 上不给 `--sign` 就只做本机签名。包里的 `LICENSES.txt` 列出用到的库和许可，打包时自动收集。

不发布就想试下载：让 `FUYU_NEXT_PAGE` 指向一个 `.json`，写 `{"server":"http://127.0.0.1:<端口>","table":[…]}`，`table` 的格式同 `pins.json`。只有开发版认，只收本机地址。

## 版本号

`release` 身份打包前先问线上的正式版和测试版清单（`fuyu.tix.xin/api/update/…` 和 GitHub 的两处，地址在 `newer.mjs`）。版本号不严格高于问到的每一个就不出包：新版和旧版读同一个更新地址，版本低了会把自己「更新」回旧版。每个通道至少要问到一处，都问不到也不出包。`dev` 身份不查。

## 正式发版前要核

- `src/fuyu/app/Cargo.toml` 和 `src/fuyu/Cargo.toml` 的版本号高于线上最新（打包脚本会拦）。
- 新版发出去以后，旧版那条线不再往同一个更新地址发更高的版本号，不然装了新版的人会被拉回旧版。
- 用真的安装包走一遍自更新和退回（现在只用假安装器走过）。
- 下载太慢时换线路还没做，只有断了接着下。
- MSI 没有。装着旧版 MSI 的人怎么升没做。
- 主程序或随包插件改了任何数据格式，发版前把 `DATA_FORMAT`（`fuyu/src/update/mod.rs`）加一。新版起不来要退回时靠它决定数据用现在的还是用升级前的备份；它变大了而升级前的备份做不成，新版不开、直接退回。正式身份打包时会打一行提醒。
- 安装包里的 `files.txt` 是退回时能动的文件清单，除它列的和主程序、`uninstall.exe` 之外，安装文件夹里的东西一个不碰。
- 界面里没有「退回旧版」的入口。
- 告诉用户：在新版里接管过代理钩子的，换回旧版前先点「移除钩子」（旧的会原样放回）；忘了点，就在旧版 设置 → AI Agent 点「连接」。

## 正式发版前还缺

- 提供本机接口（`/v1/…`）的插件 `local-api` 还没有，两个系统都缺。没有它，AI 工具列得出浮屿的工具，但一用就说连不上浮屿，`fuyu health` 和 `fuyu activity` 也一样。这个插件做好之前不发 `release`。命令行这头已经好了：`fuyu mcp`、`health`、`activity`、`--version` 都有，名字、选项、输出和退出码照旧版。旧版在 Claude Code、Codex、Cursor 的配置里写的是 `<命令行> mcp`（`bin\fuyu.exe`，Mac 上是 `Contents/MacOS/fuyu-cli`），不用改就能启动，由 `src/fuyu/sdk/cli/tests/old_settings/` 守着。
- 代码签名、MSI。这两样要用户在场，之前不做。
