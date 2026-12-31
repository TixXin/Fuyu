# 用 Rust 写第一个插件

做完你会得到一个计数插件：岛上多一页，点「加一」数字变大，重启浮屿后数字还在。工具装好的话大约十分钟。

## 准备

- [Rust](https://rustup.rs) 1.88 或更新。
- 装好的 [Fuyu Next](https://github.com/TixXin/fuyu/releases/tag/next-v0.1.2)，并且开着。

装编译目标和命令行：

```bash
rustup target add wasm32-wasip1
```

```bash
cargo install --git https://github.com/TixXin/fuyu fuyu-command --locked
```

装完运行 `fuyu plugin --help`，能看到用法就行。

## 1. 建项目

```bash
fuyu plugin new rust-count --author me
```

`--author` 填你的 GitHub 用户名（小写），只在本机玩的话随便填一个英文名。插件的 id 是 `@me/rust-count`，发布以后别再改。

## 2. 看一眼代码

`src/lib.rs` 就是整个插件：

```rust
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Counter {
    pub count: u32,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Add,
    Reset,
}

impl Plugin for Counter {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        column([
            Node::from(metric(self.count).caption(env.t("page.counted"))),
            row([button(env.t("page.add")).primary().on(Act::Add), button(env.t("page.reset")).on(Act::Reset)]).into(),
        ])
        .into()
    }

    fn act(&mut self, act: Act, _cx: &mut Cx<Act>) {
        match act {
            Act::Add => self.count += 1,
            Act::Reset => self.count = 0,
        }
    }
}
```

- `Counter` 是状态，浮屿自动保存。
- `view` 按状态返回界面，按钮上挂着动作。
- `act` 收到动作，改状态。改完浮屿会自己重画。

## 3. 检查、编译、打包

```bash
fuyu plugin check rust-count
```

```bash
fuyu plugin build rust-count --out out/rust-count
```

```bash
fuyu plugin pack out/rust-count --out out/rust-count.fuyu
```

第一次编译要下载依赖，通常一分钟以内，之后几秒。

## 4. 装上看效果

用 Fuyu Next 打开安装包。Windows（PowerShell）：

```powershell
& "$env:LOCALAPPDATA\Fuyu Next\fuyu-next.exe" "$PWD\out\rust-count.fuyu"
```

Mac：

```bash
open -a "Fuyu Next" out/rust-count.fuyu
```

> 只装了 Fuyu Next 的，直接双击也行。两个版本都装着时别双击：系统会交给正式版 Fuyu，而它装不了这个包。「打开方式」里两个都叫 Fuyu，也容易选错。

刚装好 Fuyu Next、首页还是欢迎卡片时，也可以直接点上面的「从文件安装」。

岛上会问「安装「rust-count」？」，核对名字和 id 后点「装上」。点一下岛把它展开，页头多了一个加号图标，就是这个插件的页。打开它，点「加一」，数字变大。退出浮屿再开，数字还在。

提示里会写「本地文件未审核」，因为它没经过市场。自己写的包可以放心装，别人发来的先确认来源。

## 5. 改一处试试

把 `text/zh.toml` 里的 `counted = "数到"` 改成 `counted = "点击次数"`，再打一次包：

```bash
fuyu plugin build rust-count --out out/rust-count
```

```bash
fuyu plugin pack out/rust-count --out out/rust-count-2.fuyu
```

照第 4 步打开新的包，确认替换。`pack` 不覆盖已有文件，所以换了个文件名。

## 想边改边看

装好的正式版不会自动换上你刚编的插件。经常写的话，从源码编一个调试版：

```bash
git clone https://github.com/TixXin/fuyu
```

```bash
cd fuyu && pnpm install && pnpm dev:next
```

它编好会自己启动。再开一个终端，让命令行盯着你的插件，保存就重编并换上：

```bash
fuyu plugin dev rust-count --app <调试版主程序的路径>
```

## 接下来

- [状态、界面和动作](../../../src/fuyu/sdk/GUIDE.md#3-模型状态--界面--动作)：弄懂插件怎么运转。
- [把内容放在哪](../../../src/fuyu/sdk/GUIDE.md#5-放在哪页收起条横幅首页组件)：收起条、横幅、桌面组件。
- [写测试](../../../src/fuyu/sdk/GUIDE.md#12-测试)：不开浮屿也能点按钮、拨时间。
