use app_kit::{Size, markdown::Markdown};
use gpui::{App, Window};

use super::{State, image::serve, say, state};

const ZH: &str = "## 改好了\n\n剪贴板里的**图片**现在贴一次就出来，见 [#730](https://github.com/TixXin/fuyu/issues/730)，跑过 `cargo test`。\n\n1. 先存成编号\n2. 再发出去\n   - 太大的*不收*\n   - ~~以前会卡~~\n\n> 只在 Windows 上试过。\n\n```rust\nlet kept = keep(picture).await?; // 编号\n```\n\n| 平台 | 结果 |\n|---|---|\n| Windows | 过了 |\n| macOS | 没试 |";
const EN: &str = "## Fixed\n\n**Images** in the clipboard now paste the first time, see [#730](https://github.com/TixXin/fuyu/issues/730). `cargo test` passes.\n\n1. Keep it as an id\n2. Then send it\n   - too large ones are *refused*\n   - ~~it used to hang~~\n\n> Only tried on Windows.\n\n```rust\nlet kept = keep(picture).await?; // id\n```\n\n| Platform | Result |\n|---|---|\n| Windows | passed |\n| macOS | not tried |";

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    serve(cx);
    let whole = say(cx, ZH, EN);
    let (short, picture) = (whole.clone(), say(cx, "有图：\n\n![截图](shot)\n\n没有的图：![删掉的](gone) 和 <b>不认的标签</b>", "With a picture:\n\n![Screenshot](shot)\n\nA lost one: ![deleted](gone) and <b>tags that are not read</b>"));
    let writing = say(cx, "正在写的一段，**还没有写", "A paragraph being written, **not yet");
    vec![
        state("whole", move |_, _| Markdown::new("whole", whole.clone())),
        state("three lines at most, small", move |_, _| Markdown::new("short", short.clone()).lines(3).size(Size::S)),
        state("being written", move |_, _| Markdown::new("writing", writing.clone()).writing(true)),
        state("pictures, tags", move |_, _| Markdown::new("picture", picture.clone())),
    ]
}
