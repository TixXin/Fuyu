use app_kit::code::Code;
use gpui::{App, Window};

use super::{State, state};

const RUST: &str = "/// Where the island sits.\npub fn place(area: Area, scale: f64) -> Option<Point> {\n    let half = area.width / 2.0; // 一半\n    if scale <= 0.0 {\n        return None;\n    }\n    Some(Point::new(\"top\", half * scale))\n}";
const JSON: &str = "{\n  \"tool\": \"Bash\",\n  \"timeout\": 120000,\n  \"background\": false\n}";

pub fn states(_: &mut Window, _: &mut App) -> Vec<State> {
    vec![
        state("command", |_, _| Code::new("sh", "git -C \"$HOME/projects/fuyu\" log --oneline -5 | wc -l  # 数一数").language("bash")),
        state("four lines at most", |_, _| Code::new("rs", RUST).language("rust").lines(4)),
        state("not wrapped", |_, _| Code::new("wide", RUST).language("rust").wrap(false)),
        state("data", |_, _| Code::new("json", JSON).language("json")),
        state("hidden letters", |_, _| Code::new("hidden", "rm a.txt\u{202e}txt.b\u{200b}")),
    ]
}
