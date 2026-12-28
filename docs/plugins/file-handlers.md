# 文件处理器（`fuyu.fileHandlers`）

> 浮屿 0.3.18 起。让插件处理「用户手里的文件」：压缩图片、传图床、转格式、加进文件中转。文件有三条路进来，插件只写一份声明、一条命令。

## 清单怎么写

```json
{
  "fuyu": {
    "commands": [
      { "id": "images.compress", "title": { "zh-CN": "压缩图片", "en": "Compress images" } }
    ],
    "fileHandlers": [
      {
        "id": "compress",
        "title": { "zh-CN": "压缩图片", "en": "Compress images" },
        "extensions": ["png", "jpg", "jpeg", "webp"],
        "command": "images.compress",
        "multiple": true
      }
    ]
  }
}
```

| 字段 | 说明 |
|---|---|
| `id` | 1–32 个小写字母、数字或 `-`，字母开头，同一插件内不重复 |
| `title` | 中英文都要写，岛上选处理器时显示 |
| `extensions` | 1–32 个，小写、不带点，只含字母、数字、`_`、`-`。`exe`、`com`、`bat`、`cmd`、`ps1`、`vbs`、`js`、`lnk`、`msi`、`dll`、`sh`、`app` 等能执行代码的扩展名一律不收（报 `file-handler-dangerous`） |
| `command` | 本插件 `fuyu.commands` 里一条 `mode` 不是 `view` 的命令 |
| `multiple` | 默认 `false`：多个文件时对每个文件各调用一次，每次 `files` 只有一项；`true`：把匹配的文件一次交给命令 |

一个插件最多 8 个处理器。

## 命令怎么收

```ts
ctx.commands.register("images.compress", async (args) => {
  const { files } = args as { files: string[]; source: "drop" | "open-with" | "context-menu" };
  for (const file of files) await compress(file);
});
```

- `files`：绝对路径，一次最多 200 个。只给路径，浮屿不读文件内容；文件夹和程序、脚本类文件不会交给插件。
- `source`：`drop` 是拖到岛上，`open-with` 是系统「打开方式」或 macOS 访达里选的，`context-menu` 是右键里的「用浮屿处理…」。
- 插件和浮屿同权，浮屿不另外给读路径的临时授权。没有被用户信任、跑在受限宿主里的插件，Node 的权限模型本来就读不了任意路径，要先在插件设置里信任它。

## 用户那一侧

- **拖到岛上**：文件落在岛上后，岛弹出一张通知，列出扩展名匹配的处理器，点一个就运行。只有在文件中转的拖入生效时（岛接受拖入）才有这条路；没有匹配的处理器时什么都不弹。
- **打开方式和右键**：设置 → 插件里的「系统右键与打开方式」，**默认关**，由用户打开。打开后 Windows 上浮屿只写当前用户的注册表（HKCU），做两件事：
  - 在右键菜单里加**一个**固定的「用浮屿处理…」（`HKCU\Software\Classes\*\shell\Fuyu`，`AppliesTo` 限定为所有已启用插件声明过的扩展名，`MultiSelectModel` 为 `Player`）。不按插件逐个加菜单项，Win11 新式右键菜单里要点「显示更多选项」。
  - 把浮屿加进系统的「打开方式」列表（`HKCU\Software\Classes\<.扩展名>\OpenWithProgids` 加一个固定的 `Fuyu.File.Open`），**从不改任何文件类型的默认程序**，所以只加其中一部分扩展名，见下面「哪些扩展名会进「打开方式」」。
  - 选了文件点这两个入口后，浮屿被带着 `--shell-open`（右键的还带 `--context-menu`）启动或转给已运行的浮屿。Windows 资源管理器选多个文件时，每个文件各启动一次浮屿，所以浮屿把 0.45 秒内陆续到的文件并成同一批再交给处理器；只有一个处理器匹配时直接运行，有多个时弹通知让用户选，一个都没有时告知「没有插件能处理这些文件」。
- **macOS**：Info.plist 里有一个通配的文档类型（`public.data`，`Alternate`），访达右键「打开方式」里就有浮屿，不需要开关；文件经系统事件进来，之后和上面一样。macOS 不做服务菜单，也不能按插件动态增减文档类型。
- **清理**：关掉开关、插件卸载或停用（声明的扩展名少了）、卸载浮屿时，按 `<浮屿数据目录>/shell-integration.json`（浮屿写过哪些注册表项的账本）把写过的键值删掉；卸载程序还会再扫一遍所有扩展名下的 `Fuyu.File.Open`。删不掉的下次启动重试。开发 lane 的浮屿不写注册表。

### 哪些扩展名会进「打开方式」

浮屿 0.4.5 起，声明过的扩展名都有右键菜单，但只有这两种会进 Windows 的「打开方式」列表：

- 用户给这种文件选过默认程序（选的程序还在）；
- 除浮屿外，已经有至少两个程序能打开它（算上系统里登记的默认程序）。

原因是用户没选过默认程序时，Windows 看的是有几个程序能打开这种文件：恰好一个就直接用它，两个以上就谁也不用，双击时弹出选择框。所以没有别的程序时加上浮屿，浮屿会变成默认程序，类型和图标都成了「Fuyu」；只有一个别的程序时加上浮屿，那个程序就不再是默认程序。

每次启动浮屿、开关这个设置、插件声明的扩展名有增减时都重新判断一遍，以前加过、现在不符合的会撤掉。

**插件自己专有的扩展名没有例外**：一个扩展名没有别的程序认识，可能是插件专有的，也可能只是这台电脑没装能打开它的程序（例如没装编辑器时的 `.md`），浮屿分不出来。这类文件从右键菜单的「用浮屿处理…」或拖到岛上交给插件，插件的使用说明里写这两条路，不要写「双击打开」。

## 检查

`fuyu-plugin check` 报的编号：`file-handler-command`、`file-handler-extension`、`file-handler-dangerous`，见[报错编号](errors.md)。市场审核对声明了 `fileHandlers` 的插件标黄，安装确认里会写「可以出现在资源管理器 / 访达的右键菜单里，并读取你选中的文件」。

## 测试

`fuyu-plugin/testing` 里用 `await host.command("images.compress", { files: [...], source: "drop" })` 直接跑命令（见[测试插件](testing.md)），不需要真的拖文件。
