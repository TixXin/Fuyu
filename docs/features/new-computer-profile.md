# 配置包：新电脑三分钟配齐浮屿

配置包（`.fuyu-profile`）把「怎么用浮屿」存成一个 JSON 文件：装了哪些插件和它们的设置、开了哪些内置功能、岛的布局和外观、插件快捷键。换电脑、重装系统或给同事一份同样的工作流时，导入它就能配好。格式、哪些东西不导出、实现细节见 [profile.md](../architecture/profile.md)，命令行和退出码的契约见 [contracts.md](../architecture/contracts.md)「配置包 `.fuyu-profile` 与命令行」。E119.16（#1920），2026-12-11 起。

## 和备份、同步有什么不一样

| | 配置包 | 设置备份 | 跨设备同步 |
|---|---|---|---|
| 内容 | 工作流：插件、内置功能、布局、外观、快捷键 | 这台电脑的全部设置原样 | 待办、短语、书签和一部分设置，持续合并 |
| 本机专属项（屏幕、路径、保存目录） | 不带 | 带 | 按白名单剔除 |
| 插件 | 列出要装的，确认后一起装 | 不装 | 提示一键装回 |
| 能不能放进 Git、能不能 diff | 能：排好序、缩进的 JSON | 不方便 | 不适用 |
| 适合 | 新电脑、重装、分享给别人 | 回滚到某个时间点 | 两台电脑一直保持一致 |

密钥（密码、令牌、API Key 这类）三样都不导出，配置包读入时还会再洗一遍。

## 在界面里用

- **导出**：设置 → 通用 → 备份与恢复，「导出配置包」一行点「导出…」，文件写进下载文件夹，名字是 `fuyu-<日期>-<时间>.fuyu-profile`。
- **导入**：同一处「导入配置包」一行点「选择文件…」；新电脑第一次打开浮屿时，新手引导的「你从哪来」也有「导入配置包」一项。
- 导入后先弹出确认：要装哪些插件（市场里有新的大版本会提示）、哪些手动安装的插件要自己装、要开关哪些插件和内置功能、要改哪些设置。点「应用」才开始，不点什么都不改。
- 设置是按字段合并的：配置包里没有的字段保留这台电脑原来的值。从另一个系统（Windows ↔ Mac）导出的配置包，快捷键不带过来，确认框里会说跳过了几项。

## 命令行

Windows 是安装目录里的 `fuyu.exe`（默认 `%LOCALAPPDATA%\Fuyu\fuyu.exe`），Mac 是 `/Applications/Fuyu.app/Contents/MacOS/fuyu`。

```text
fuyu profile export <文件> [--force]   把这台电脑的配置包写到 <文件>，不启动岛
fuyu profile apply <文件|https 地址>    交给岛：弹出确认，点应用才执行
fuyu plugins install <@scope/name>      打开某个市场插件的安装确认
fuyu profile --help                     打印用法
```

| 退出码 | 意思 |
|---|---|
| 0 | 成功；`apply`、`install` 是已经交给岛 |
| 1 | 失败（例如找不到浮屿的数据文件夹） |
| 2 | 用法不对 |
| 3 | 文件不是配置包、版本太新、地址不是 https、插件名不对 |
| 4 | 写不了文件；目标已存在又没写 `--force` 也是 4 |

- 岛已经在运行时，`apply` 和 `install` 交给它就退出；没在运行时这条命令本身就会启动岛，不会退出。脚本里要等它结束的，先把浮屿打开，再跑 `apply`（下面的例子都这样写）。
- `apply` 的地址只收 `https://`，岛来下载，最多等 20 秒、最大 1 MB。本地文件在交给岛之前就先检查，格式不对直接退出码 3。
- 应用前一定要在确认框里点「应用」，没有跳过确认的参数。
- Windows 上 `fuyu.exe` 是窗口程序：在 cmd 里直接跑会立刻回到提示符；PowerShell 里要拿退出码用 `Start-Process -Wait -PassThru`。

## Windows：winget configure

winget 没有「给应用装扩展」的官方资源，所以用 `PSDscResources/Script` 跑两步：没装就从 GitHub Release 下最新的安装包静默安装，再打开浮屿、交给它配置包。Microsoft Store 版（`winget install --id 9NBVDB94KX37 --source msstore`）目前没有命令行入口，下面的例子装的是 GitHub Release 的安装版；用商店版的话装好后在新手引导里点「导入配置包」。

把配置包放在 `C:\Users\<你>\dotfiles\fuyu.fuyu-profile`（或改成 https 地址），保存成 `fuyu.dsc.yaml`，然后运行 `winget configure -f fuyu.dsc.yaml`：

```yaml
# yaml-language-server: $schema=https://aka.ms/configuration-dsc-schema/0.2
properties:
  configurationVersion: 0.2.0
  resources:
    - resource: PSDscResources/Script
      id: fuyu-install
      directives:
        description: Install Fuyu from the latest GitHub release
        allowPrerelease: true
      settings:
        GetScript: |
          @{ Result = (Test-Path "$env:LOCALAPPDATA\Fuyu\fuyu.exe").ToString() }
        TestScript: |
          Test-Path "$env:LOCALAPPDATA\Fuyu\fuyu.exe"
        SetScript: |
          $release = Invoke-RestMethod https://api.github.com/repos/TixXin/fuyu/releases/latest
          $asset = $release.assets | Where-Object { $_.name -like '*_x64-setup.exe' } | Select-Object -First 1
          $setup = Join-Path $env:TEMP $asset.name
          Invoke-WebRequest $asset.browser_download_url -OutFile $setup
          Start-Process -FilePath $setup -ArgumentList '/S' -Wait
    - resource: PSDscResources/Script
      id: fuyu-profile
      dependsOn:
        - fuyu-install
      directives:
        description: Hand the Fuyu profile to Fuyu
        allowPrerelease: true
      settings:
        GetScript: |
          @{ Result = (Test-Path "$env:LOCALAPPDATA\Fuyu\profile-applied.txt").ToString() }
        TestScript: |
          Test-Path "$env:LOCALAPPDATA\Fuyu\profile-applied.txt"
        SetScript: |
          $fuyu = "$env:LOCALAPPDATA\Fuyu\fuyu.exe"
          $profileFile = "$env:USERPROFILE\dotfiles\fuyu.fuyu-profile"
          if (-not (Get-Process fuyu -ErrorAction SilentlyContinue)) { Start-Process $fuyu; Start-Sleep -Seconds 5 }
          $run = Start-Process -FilePath $fuyu -ArgumentList 'profile', 'apply', "`"$profileFile`"" -Wait -PassThru
          if ($run.ExitCode -ne 0) { throw "fuyu profile apply exited with $($run.ExitCode)" }
          Set-Content "$env:LOCALAPPDATA\Fuyu\profile-applied.txt" (Get-Date -Format o)
```

- 第二步只是把配置包交给岛，确认框弹出后还要你点「应用」；`profile-applied.txt` 让再跑一次 `winget configure` 时不再弹。想重新应用就删掉它。
- 想把别的软件也一起装，在 `resources` 里照常加 `Microsoft.WinGet.DSC/WinGetPackage`。

## Mac：Brewfile

浮屿还没有 Homebrew cask，安装和应用都在 `brew bundle` 之后用一段脚本做。不要在 Brewfile 里用 `system "…"` 调浮屿：Brewfile 是 Ruby，`system` 在读文件时就执行，那时候东西还没装好。

`Brewfile`（其他软件照常写）：

```ruby
brew "git"
cask "visual-studio-code"
```

`setup-fuyu.sh`，放在 Brewfile 旁边，`brew bundle && sh setup-fuyu.sh`：

```sh
#!/bin/sh
set -e
profile="$HOME/dotfiles/fuyu.fuyu-profile"
app="/Applications/Fuyu.app"
if [ ! -d "$app" ]; then
  url=$(curl -fsSL https://api.github.com/repos/TixXin/fuyu/releases/latest | grep -o 'https://[^"]*_aarch64\.dmg' | head -n 1)
  dmg="$(mktemp -d)/Fuyu.dmg"
  curl -fsSL "$url" -o "$dmg"
  mount=$(hdiutil attach -nobrowse "$dmg" | tail -n 1 | cut -f 3-)
  cp -R "$mount/Fuyu.app" /Applications/
  hdiutil detach "$mount" -quiet
fi
open -a Fuyu
sleep 5
"$app/Contents/MacOS/fuyu" profile apply "$profile"
```

- 用 `curl` 下载的安装包不带「来自互联网」的隔离标记，第一次打开不会被拦；从浏览器下载的仍按 [macos-install.md](macos-install.md) 处理。
- 只发了 Apple 芯片（`aarch64`）的包。

## 还没做

- 签名：格式里留了 `signature`，导入时提示「未签名」，不校验（像 VS Code Profiles 那样的签名以后做）。
- 插件的 `ctx.storage` 快照：格式里留了 `plugins[].storage`，导入时列出来但不写，等插件存储同步（E119.17）。
- 离线包 `--offline`（把插件包和运行时一起打包）：方案在 [profile.md](../architecture/profile.md)「离线包」，留给 P2 M8。
- 双击 `.fuyu-profile` 文件打开：没加系统文件关联。
- Microsoft Store 版的命令行入口（`AppExecutionAlias`）。
