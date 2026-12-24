# packaging

安装包：Windows、Mac、商店版。里面没有插件，只有「默认下哪些插件」的名单。

市场还没通之前（M1），`bundled.json` 里列的插件随包带上，放在安装目录的 `bundled/`。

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

## 安装模板

`windows/installer.nsi` 抄自旧版的 `src/desktop/tauri/windows/installer.nsi`（Tauri CLI 2.12.4 的模板加浮屿的改动），去掉注释，改了两处：快捷方式名可以从外面给；卸载时的 `--uninstall-cleanup` 要定义了 `FUYU_UNINSTALL_CLEANUP` 才跑。`/P` `/UPDATE` `/R` `/ARGS` 没动。

## 正式发版前还缺

- 新版主程序支持 `--uninstall-cleanup`（卸载时清钩子、凭据和家目录），然后打开 `FUYU_UNINSTALL_CLEANUP`。清钩子指还回去：接管过旧版的，要把旧版的钩子写回，不只是删掉自己的。
- 接管前的备份 `*.before-fuyu-next` 只有一份，第二次接管会盖掉第一次的。文件里新旧钩子混着时接管，最早那份干净的就没了；已有备份时不能覆盖。
- `.fuyuaction` 的打开方式和 `fuyu://` 链接。便携版默认不写注册表。
- 代码签名、MSI。这两样要用户在场，之前不做。
