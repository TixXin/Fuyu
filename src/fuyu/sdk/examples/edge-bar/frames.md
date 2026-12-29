# 用两扇模拟窗口核对计数器

选下面一种写法。每段都让同一个计数器画两扇窗，中文和英文各从零开始。只在内存里画树、点「加一」，不调用系统服务，也不打开原生窗口。

两份清单都只写了一个 `bar`。这里给 `plugin-window/v1` 传完整的模拟窗口 id `bar#bottom` 和 `bar#right`，不另填 `instance` 或组件数据。这样能分开记帧，不能说明清单已声明多实例。两扇窗共用一个计数值。

| 操作 | 两端应看到什么 |
| --- | --- |
| 先画底条 328×56 深色，再画右栏 112×720 浅色 | 高大于宽就竖排，否则横排。横排的 `stack.across` 为真，竖排为假或省略。各有一个数字和四个按钮。 |
| 不传帧重画底条，再点「加一」 | 底条仍是 328×56 深色。两边都显示 1，右栏仍是 112×720 浅色。 |
| 只把底条高度改成 80，再重画 | 仍是横排。看 `view` 收到的帧才能核实短边和深浅，树里没有这两个读数。 |
| 把底条改成 288×80，再改成 287×80 | 长边正好 288 时仍有五项。两边都小于 288 时，根节点就是「关闭」按钮。 |
| 故意漏掉右栏的 `#right` | 裸 `bar` 没画过，会用假主程序的默认帧。再读完整 id，右栏的帧还在。 |

## Rust 插件

把代码放在 `rust/examples/frames.rs`，用本机目标的 Rust 示例入口。插件发布时编成 wasm，但 [`fake`](../../plugin/src/lib.rs) 只在非 wasm 目标上导出。这里直接用 [`edge-bar-rust` 的 rlib 和已有依赖](rust/Cargo.toml)，包括 `fuyu-plugin` 和开启 `derive` 的 `serde`。

`Probe` 记录最后一帧，把画树、动作和文案交给[原来的 Counter](rust/src/lib.rs)。[`Fake::start`](../../plugin/src/fake.rs) 用 [`Start::new`](../../api/src/message.rs) 带上支持的节点。缺 `stack` 或 `button` 时，这个 Rust 计数器会先退到只画数字。

```rust
use std::cell::Cell;

use edge_bar_rust::{Act, Counter};
use fuyu_plugin::{Cx, Env, Frame, Node, Plugin, Point, Surface, Texts, api::ViewFrame, fake::Fake};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Probe {
    counter: Counter,
    #[serde(skip)]
    last: Cell<Frame>,
}

impl Plugin for Probe {
    type Act = Act;
    const TEXT: Texts = Counter::TEXT;

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        self.last.set(env.frame().area);
        self.counter.view(surface, env)
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        self.counter.act(act, cx);
    }
}

fn frame(width: u32, height: u32, dark: bool) -> ViewFrame {
    ViewFrame { area: Frame::new(width, height, dark), widget: None }
}

fn stack(tree: Node, across: bool) {
    let Node::Stack(s) = tree else { panic!("expected stack") };
    assert_eq!(s.across, across);
    assert_eq!(s.children.len(), 5);
}

fn main() {
    let bottom = Surface::new(Point::Window, "bar#bottom");
    let right = Surface::new(Point::Window, "bar#right");
    for (locale, add, undo, reset, close) in [
        ("zh-CN", "加一", "撤销", "清零", "关闭"),
        ("en", "Add", "Undo", "Reset", "Close"),
    ] {
        let mut host = Fake::<Probe>::new().locale(locale).start();
        host.show(&bottom);
        host.show(&right);
        stack(host.render_with_frame(&bottom, frame(328, 56, true)), true);
        stack(host.render_with_frame(&right, frame(112, 720, false)), false);
        stack(host.render(&bottom), true);
        assert_eq!(host.plugin().last.get(), Frame::new(328, 56, true));
        assert_eq!(host.texts(&bottom), ["0", add, undo, reset, close]);

        host.click(&bottom, add);
        assert_eq!(host.texts(&bottom)[0], "1");
        assert_eq!(host.texts(&right)[0], "1");
        assert_eq!(host.plugin().last.get(), Frame::new(112, 720, false));

        stack(host.render_with_frame(&bottom, frame(328, 80, true)), true);
        stack(host.render(&bottom), true);
        assert_eq!(host.plugin().last.get(), Frame::new(328, 80, true));
        stack(host.render_with_frame(&bottom, frame(288, 80, true)), true);
        let small = host.render_with_frame(&bottom, frame(287, 80, true));
        assert!(matches!(small, Node::Button(b) if b.label == close));
        assert_eq!(host.texts(&bottom), [close]);

        host.render(&Surface::new(Point::Window, "bar"));
        assert_eq!(host.plugin().last.get(), Frame::new(640, 360, true));
        stack(host.render(&right), false);
        assert_eq!(host.plugin().last.get(), Frame::new(112, 720, false));
        host.stop();
    }
}
```

## Node 插件

放在 `node/frames.mjs`，用可直接导入 TypeScript 的 Node（如 Node 24）。沿用 [package.json](node/package.json) 的本地开发依赖 `@fuyu-app/plugin`，从[公开子路径](../../node/package.json)导入 `fake`。直接导入[计数器入口](node/src/index.ts)时，按 [中文](node/text/zh.toml)和[英文](node/text/en.toml)传入文案表。漏传时 `env.text` 会返回键名，点「加一」就找不到按钮。

```js
import assert from 'node:assert/strict'
import { points, surface } from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'
import counter from './src/index.ts'

const texts = {
  zh: { add: '加一', undo: '撤销', reset: '清零', close: '关闭' },
  en: { add: 'Add', undo: 'Undo', reset: 'Reset', close: 'Close' }
}
const bottom = surface(points.Window, 'bar#bottom')
const right = surface(points.Window, 'bar#right')
const frame = (width, height, dark) => ({ width, height, dark })

function stack(tree, across) {
  assert.equal(tree.stack.across ?? false, across)
  assert.equal(tree.stack.children.length, 5)
}

for (const [locale, { add, undo, reset, close }] of Object.entries(texts)) {
  let last
  const probe = {
    ...counter,
    view(state, s, env) {
      const { width, height, dark } = env.frame
      last = frame(width, height, dark)
      return counter.view(state, s, env)
    }
  }
  const host = fake(probe, { texts }).locale(locale).start()
  host.show(bottom)
  host.show(right)
  stack(host.render(bottom, frame(328, 56, true)), true)
  stack(host.render(right, frame(112, 720, false)), false)
  stack(host.render(bottom), true)
  assert.deepEqual(last, frame(328, 56, true))
  assert.deepEqual(host.texts(bottom), ['0', add, undo, reset, close])

  host.click(bottom, add)
  assert.equal(host.texts(bottom)[0], '1')
  assert.equal(host.texts(right)[0], '1')
  assert.deepEqual(last, frame(112, 720, false))

  stack(host.render(bottom, frame(328, 80, true)), true)
  stack(host.render(bottom), true)
  assert.deepEqual(last, frame(328, 80, true))
  stack(host.render(bottom, frame(288, 80, true)), true)
  const small = host.render(bottom, frame(287, 80, true))
  assert.equal(small.button.label, close)
  assert.deepEqual(host.texts(bottom), [close])

  host.render(surface(points.Window, 'bar'))
  assert.deepEqual(last, frame(400, 400, false))
  stack(host.render(right), false)
  assert.deepEqual(last, frame(112, 720, false))
  host.stop()
}
```

## 什么时候要重新给帧

- 不传帧的 `render` 按完整的 `Surface` 沿用上一次成功绘制的帧。`texts` 读文字、`click` 找按钮时也会这样重画。没有记录时，Rust 重画用 640×360 深色，Node 用 400×400 浅色。仅调用 `show` 不会画首帧。未显示的目标最多缓存 128 份，再加就淘汰最早绘制的那份。
- `hide` 只模拟 `visible = false`。隐藏回调还能读旧帧，回调结束后清掉这一份。它不会关闭原生窗口，也不模拟[自动暂收](README.md#收起后怎么找回)。
- 收到普通关闭通知就清掉该帧。拒绝重开（`Closed::HandedBack` / `'handed-back'`）时，只有仍标为可见的那扇窗口保留帧。模拟这些通知用 `host.send`，写法见 [Rust](../../plugin/tests/fake_frames.rs#L380) 和 [Node](../../node/test/fake-window-frames.test.mjs#L83)。上面的代码只检查「关闭」按钮，不点它，也不模拟 `close_window` 的答复。
- 绘制被拒绝也会丢掉该目标的旧帧。例如给窗口错传组件帧，Rust 的 `render_with_frame` 会 panic，Node 的 `render` 会抛出 `bad-params`。下一次要核原尺寸，得显式重传。
- 假主程序停机时，Rust 等停机请求完成再清空，Node 处理 `stop` 时清空。新宿主即使恢复了计数，也要重新给帧。详见 [Rust 帧处理](../../plugin/src/fake/frames.rs)、[Node 假主程序](../../node/fake.mjs)和[帧缓存](../../node/widgets.mjs)。

Windows 和 Mac 都传逻辑尺寸。真机上还要看贴边位置、Windows DPI 换算、Mac 点数、跨屏、键盘焦点，以及拖过内沿后隐藏再唤出能否保留厚度。步骤见[拖动内沿](README.md#拖动内沿)。
