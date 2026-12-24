use app_kit::{Opt, Tone, form::{Control, Field, Form, FormSpec, Section, Value}, input::Limits};
use gpui::{App, AppContext, Window};

use super::{State, say, state};

fn spec(cx: &App) -> FormSpec {
    let tones = vec![Opt::new("bell", say(cx, "铃声", "Bell")), Opt::new("wood", say(cx, "木鱼", "Woodblock")), Opt::new("none", say(cx, "不响", "Silent"))];
    let days = vec![Opt::new("mon", say(cx, "周一", "Mon")), Opt::new("wed", say(cx, "周三", "Wed")), Opt::new("fri", say(cx, "周五", "Fri"))];
    let limits = Limits { min: 1.0, max: 180.0, step: 1.0 };
    FormSpec {
        name: say(cx, "计时设置", "Timer settings"),
        search: true,
        sections: vec![
            Section {
                title: say(cx, "提醒", "Reminders"),
                hint: say(cx, "时间到了怎么叫你", "What happens when the time is up"),
                fields: vec![
                    Field::new("ring", say(cx, "响一声", "Ring"), Control::Toggle(true)).default(Value::Flag(false)).help(say(cx, "静音时不响，只闪一下", "Only flashes when the sound is muted")),
                    Field::new("tone", say(cx, "声音", "Sound"), Control::Choice { options: tones.clone(), value: "wood".into(), cards: false }),
                    Field::new("volume", say(cx, "音量", "Volume"), Control::Slider { value: 60.0, limits: Limits { min: 0.0, max: 100.0, step: 5.0 }, unit: "%".into(), bound: None }).newly(),
                    Field::new("again", say(cx, "再响一次", "Ring again"), Control::Toggle(false)).blocked(say(cx, "先选一个会响的声音", "Pick a sound first")),
                    Field::new("days", say(cx, "哪几天", "Days"), Control::Multi { options: days, values: vec!["mon".into(), "fri".into()] }),
                ],
            },
            Section {
                title: say(cx, "默认", "Defaults"),
                hint: "".into(),
                fields: vec![
                    Field::new("length", say(cx, "时长（分钟）", "Length (minutes)"), Control::Number { value: 25.0, limits }).default(Value::Number(20.0)),
                    Field::new("label", say(cx, "名字", "Name"), Control::Text { value: "".into(), placeholder: say(cx, "不写就叫「计时」", "“Timer” when empty") }),
                    Field::new("place", say(cx, "显示在", "Shown in"), Control::Select { options: tones, value: "bell".into(), search: false }),
                    Field::new("often", say(cx, "常用时长", "Often used"), Control::Items { items: vec!["5".into(), "25".into(), "45".into()], most: 6, placeholder: say(cx, "加一个，按回车", "Add one, press Enter") }),
                    Field::new("keys", say(cx, "打开它", "Open it"), Control::Shortcut { value: "Ctrl+Shift+T".into(), trouble: "".into() }).default(Value::Text("Ctrl+Alt+T".into())),
                    Field::new("pause", say(cx, "暂停", "Pause it"), Control::Shortcut { value: "Alt+P".into(), trouble: say(cx, "别的软件占着这个快捷键", "Another program uses these keys") }),
                    Field::new("skip", say(cx, "跳过", "Skip it"), Control::Shortcut { value: "".into(), trouble: "".into() }),
                    Field::new("words", say(cx, "到点说什么", "What to say"), Control::Long { value: say(cx, "起来走走\n喝口水", "Take a walk\nDrink some water"), placeholder: "".into(), lines: 5 }),
                    Field::new("state", say(cx, "系统通知", "Notifications"), Control::Status { text: say(cx, "已允许", "Allowed"), tone: Tone::Good }),
                    Field::new("clear", say(cx, "历史记录", "History"), Control::Button { label: say(cx, "清空", "Clear"), tone: Tone::Danger, confirm: Some(say(cx, "真的清空？", "Really clear?")) }),
                ],
            },
        ],
    }
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let form = cx.new(|cx| Form::new(spec(cx), cx));
    vec![state("settings", move |_, _| form.clone())]
}
