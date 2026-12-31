# 用 Node 写第一个插件

做完你会得到一个计数插件：岛上多一页，点一下按钮数字加一，重启浮屿后数字还在。工具装好的话大约十分钟。

## 准备

- [Node](https://nodejs.org) 22.12 或更新。
- [Rust](https://rustup.rs)，只用来装命令行。写插件本身用不到。
- 装好的 [Fuyu Next](https://github.com/TixXin/fuyu/releases/tag/next-v0.1.1)，并且开着。

装命令行：

```bash
cargo install --git https://github.com/TixXin/fuyu fuyu-command --locked
```

装完运行 `fuyu plugin --help`，能看到用法就行。

## 1. 建项目

```bash
fuyu plugin new node-count --author me --runtime node
```

```bash
cd node-count && npm install --ignore-scripts
```

`--author` 填你的 GitHub 用户名（小写），只在本机玩的话随便填一个英文名。插件的 id 是 `@me/node-count`，发布以后别再改。

## 2. 看一眼代码

`src/index.ts` 就是整个插件：

```ts
import { definePlugin, view } from '@fuyu-app/plugin'

type State = { count: number }

export default definePlugin<State, 'add'>({
  initial: () => ({ count: 0 }),
  view(state, _surface, env) {
    return view.button(env.text('count').replace('{n}', String(state.count)), 'add')
  },
  act(state, action) {
    if (action === 'add') state.count++
  }
})
```

- `initial` 给出最初的状态，之后浮屿自动保存。
- `view` 按状态返回界面，按钮上挂着动作 `'add'`。
- `act` 收到动作，改状态。改完浮屿会自己重画。

## 3. 检查、编译、打包

在项目文件夹里：

```bash
fuyu plugin check
```

```bash
fuyu plugin build . --out ../out/node-count
```

```bash
fuyu plugin pack ../out/node-count --out ../out/node-count.fuyu
```

## 4. 装上看效果

用 Fuyu Next 打开安装包。Windows（PowerShell）：

```powershell
& "$env:LOCALAPPDATA\Fuyu Next\fuyu-next.exe" "$PWD\..\out\node-count.fuyu"
```

Mac：

```bash
open -a "Fuyu Next" ../out/node-count.fuyu
```

> 只装了 Fuyu Next 的，直接双击也行。两个版本都装着时别双击：系统会交给正式版 Fuyu，而它装不了这个包。「打开方式」里两个都叫 Fuyu，也容易选错。

刚装好 Fuyu Next、首页还是欢迎卡片时，也可以直接点上面的「从文件安装」。

岛上会问「安装「计数器」？」，后面跟着 `@me/node-count`。「计数器」是模板里写的名字，在 `package.json` 的 `fuyu.title` 里改。核对后点「装上」。第一次装 Node 插件时，提示里会写「还没准备 Node，确认后按需下载」，网络正常的话十几秒就好。

看到「装好了」以后，点一下岛把它展开，页头多了一个方块图标，就是这个插件的页。打开它，点「已点 0 次」，数字加一。退出浮屿再开，数字还在。

提示里会写「本地文件未审核」，因为它没经过市场。自己写的包可以放心装，别人发来的先确认来源。

## 5. 不开浮屿也能试

开发包带一个假主程序，在终端里就能点按钮。在项目里新建 `preview.mjs`：

```js
import { page } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import counter from './target/fuyu/node-count/plugin.mjs'

const host = fake(counter).locale('zh-CN').start()
host.show(page())
const [label] = host.texts()
host.click(page(), label)
console.log(label, host.texts()[0])
host.stop()
```

开一个终端运行 `fuyu plugin dev`，它盯着源码，保存就重编。再开一个终端：

```bash
node --watch preview.mjs
```

终端会显示点之前和点之后的按钮文字。改 `text/zh.toml` 里的文案，保存，看它跟着变。

## 想在真的岛上边改边看

装好的正式版不会自动换上你刚编的插件。经常写的话，从源码编一个调试版：

```bash
git clone https://github.com/TixXin/fuyu
```

```bash
cd fuyu && pnpm install && pnpm dev:next
```

它编好会自己启动。再到插件文件夹运行：

```bash
fuyu plugin dev --app <调试版主程序的路径>
```

看到「要先下载 Node」，说明调试版还没有可用的 Node，等它准备好再试，或先用上面的假主程序。

## 接下来

- [状态、界面和动作](../../../src/fuyu/sdk/node/GUIDE.md#2-写状态和界面--state-and-views)：弄懂插件怎么运转。
- [把内容放在哪](places-node.md)：收起条、横幅、桌面组件。
- [写测试](../../../src/fuyu/sdk/node/GUIDE.md#4-测试和打包--test-and-bundle)：把上面的假主程序写成测试。
