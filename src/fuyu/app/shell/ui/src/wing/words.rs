use app_kit::Lang;
use app_shell_core::wing::WingEdge;
use gpui::SharedString;

pub const fn wing_name(edge: WingEdge, lang: Lang) -> &'static str {
    match (edge, lang) {
        (WingEdge::Left, Lang::Zh) => "左侧边翼",
        (WingEdge::Right, Lang::Zh) => "右侧边翼",
        (WingEdge::Left, Lang::En) => "Left side panel",
        (WingEdge::Right, Lang::En) => "Right side panel",
    }
}

pub fn handle_name(edge: WingEdge, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("打开{}", wing_name(edge, lang)).into(),
        Lang::En => match edge {
            WingEdge::Left => "Open the left side panel".into(),
            WingEdge::Right => "Open the right side panel".into(),
        },
    }
}
