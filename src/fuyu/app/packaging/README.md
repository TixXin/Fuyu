# packaging

安装包：Windows、Mac、商店版。里面没有插件，只有「默认下哪些插件」的名单。

市场还没通之前（M1），`bundled.json` 里列的插件随包带上，放在安装目录的 `bundled/`，Mac 上放在应用包的 `Contents/Resources/bundled/`。

装上时开不开只在这台电脑第一次装它时定：旧版的数据在，照旧版的开关（对应关系在 `app/migrate/src/switches.rs`）；不在，按插件自己说的——`[package.metadata.fuyu]` 里写了 `off_at_first = true` 的装上是关着的，其余开着。装过以后不再动，用户改过的不会被盖掉。

两个系统共用的步骤（取已提交的代码、编译、打插件、起文件名、只留两份）和两种身份的名字在 `package.mjs`，各自的在 `windows/`、`mac/`。

## 包里不带本机路径

编译时把用户目录、cargo 和 rustup 目录、仓库、构建目录换成固定的假名（`paths.mjs`），主程序、命令行和插件都管；装包前再把要进包的每个文件搜一遍，还搜得到就不出包。`--app`、`--cli`、`--bundled` 给的现成东西同样要过这一关。

## 出 Windows 包

```powershell
pnpm heavy -- node src/fuyu/app/packaging/windows/build.mjs
```

打的是已提交的代码：默认 `HEAD`，`--commit <提交>` 换一个，工作区里没提交的改动不进包。`--identity dev|release` 选身份，默认 `dev`；`--target-dir`、`--out` 改构建和产出位置。出来两样：安装程序和便携版压缩包，只出包，不安装。文件名带版本、日期和提交号；产出目录里每样只留这次和上一份。

| | `dev` | `release` |
|---|---|---|
| 名字 | Fuyu Next | Fuyu |
| 标识 | `com.tixxin.fuyu-next.dev` | `com.tixxin.fuyu` |
| 主程序 | `fuyu-next.exe` | `fuyu.exe` |
| 装的时候清旧版留下的 `plugins-v3\`、`bin\*.old` | 不清 | 清 |
| `.fuyu` | 只进「打开方式」候选，卸载时收回 | 设成默认，沿用旧版的登记名 |

开发版的主程序改名，是因为安装程序按进程名找「正在运行的自己」，同名会碰到装着的浮屿。两种身份的 `bin\fuyu.exe` 都是命令行，`fuyu relay` 用它。

## 出 Mac 包

```bash
FUYU_HEAVY_REMOTE=off pnpm heavy -- node src/fuyu/app/packaging/mac/build.mjs
```

只能在 Apple 芯片的 Mac 上跑。`--identity`、`--commit`、`--target-dir`、`--out` 和 Windows 那份一样。出来的是一个文件夹，名字带版本、日期和提交号，里面是 `Fuyu Next.app` 或 `Fuyu.app`；只留这次和上一份。只出包，不签名，不启动，不放进「应用程序」。

- 默认产出在 `src/fuyu/app/target/package/dist/`。`release` 身份的包和装着的浮屿同一个标识，别双击，也别留在硬盘上：系统见到它，`fuyu://` 就可能打开错的那个。脚本跑完不管成没成都清掉 `target/package/stage/`，不会另外留一份；中途被强行停掉的除外，再跑一次就清。
- `--app <主程序>`、`--cli <命令行>` 用编好的，不再编；`--bundled <文件夹>` 用打好的插件，`--adapter <MediaRemoteAdapter.framework>` 用现成的。四样都给就不碰 cargo，几秒钟出一个包。给的东西和 `--out` 都不能放在构建目录的 `stage/`、`source/`、`export/` 里，那三个每次都会清。
- 用了这四样里的任何一样，名字最后就多 `-handmade`：里面的东西不一定出自那个提交，不能冒充它。这种包自己留两份，不顶掉正经打的。
- 主程序和命令行编的时候就定了身份：主程序的数据目录、密码、开机自启都跟着它走，命令行照它找 `local-api.json`。所以给的主程序或命令行和 `--identity` 对不上就不打。
- `MediaRemoteAdapter.framework` 由 `scripts/macos/mediaremote-adapter.mjs` 备好：第一次会从 GitHub 下源码、编译、做一次本机签名（不用证书），以后直接用。
- 出完会自己查：清单和文字 `plutil -lint` 过，该有的文件都在（插件照那个提交的 `bundled.json` 数），多出来的不收，`Contents/MacOS` 里只有两个能跑的程序。

| | `dev` | `release` |
|---|---|---|
| 名字 | Fuyu Next / 浮屿 Next | Fuyu / 浮屿 |
| 标识 | `com.tixxin.fuyu-next.dev` | `com.tixxin.fuyu` |
| 主程序 | `Contents/MacOS/fuyu-next` | `Contents/MacOS/fuyu` |
| `fuyu://` | 不登记 | 登记 |
| `.fuyu` | 只进「打开方式」候选 | 设成默认 |
| `.fuyuaction` | 不登记 | 登记，归浮屿 |

| 东西 | 放在 `Contents/` 的哪里 |
|---|---|
| 命令行 | `MacOS/fuyu-cli`，路径写在别人的 AI 工具配置里，不能变 |
| 自带的插件 | `Resources/bundled/<插件>/` |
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
