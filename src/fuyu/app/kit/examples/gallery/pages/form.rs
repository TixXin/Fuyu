use app_kit::{Opt, Theme, Tone, form::{Control, Field, Form, FormEvent, FormSpec, Record, Section, Value}, input::Limits};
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
                    Field::new("tone", say(cx, "声音", "Sound"), Control::Choice { options: tones.clone(), value: "wood".into(), cards: false }).default(Value::Text("wood".into())),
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
    form.update(cx, |form, cx| form.set_reset_keys([("tone".into(), true)], cx));
    cx.subscribe(&form, |form, event: &FormEvent, cx| {
        if let FormEvent::Change { key, .. } = event && key == "tone" {
            form.update(cx, |form, cx| form.set_reset_keys([(key.clone(), true)], cx));
        }
    }).detach();
    vec![state("settings", move |_, _| form.clone())]
}

pub fn picks(_: &mut Window, cx: &mut App) -> Vec<State> {
    let shown = |id: &'static str, icon: &'static str, zh, en| Opt::new(id, say(cx, zh, en)).icon(icon.into());
    let bar = vec![shown("time", "clock", "时间", "Time"), shown("agents", "bot", "AI 会话", "AI sessions"), shown("music", "music", "正在放的歌", "Now playing"), shown("battery", "battery-medium", "电量", "Battery")];
    let spec = FormSpec {
        name: say(cx, "收起的岛", "Collapsed island"),
        search: false,
        sections: vec![Section {
            title: say(cx, "收起的岛", "Collapsed island"),
            hint: "".into(),
            fields: vec![
                Field::new("bar", say(cx, "显示哪些", "What it shows"), Control::Switches { options: bar, on: vec!["time".into(), "agents".into(), "music".into()], least: 1 }).default(Value::Many(vec!["time".into()])),
                Field::new("accent", say(cx, "强调色", "Accent colour"), Control::Color { value: "#3B82F6".into() }).default(Value::Text("".into())),
                Field::new("ink", say(cx, "文字颜色", "Text colour"), Control::Color { value: "".into() }),
                Field::new("from", say(cx, "安静时段从", "Quiet from"), Control::Time { value: "22:30".into() }),
                Field::new("week", say(cx, "哪几天", "On these days"), Control::weekdays(vec!["1".into(), "2".into(), "3".into(), "4".into(), "5".into()], Theme::of(cx).lang)),
                Field::new("until", say(cx, "到哪天为止", "Until"), Control::Date { value: "2027-01-15".into() }),
                Field::new("token", say(cx, "访问令牌", "Access token"), Control::Secret { kept: true, placeholder: "".into() }).help(say(cx, "只存在这台电脑上", "Kept on this computer only")),
                Field::new("folder", say(cx, "保存位置", "Save to"), Control::Path { value: "D:\\Pictures\\Screenshots\\Fuyu".into(), folder: true }),
                Field::new("sound", say(cx, "自己的声音", "Your own sound"), Control::Path { value: "".into(), folder: false }),
            ],
        }],
    };
    let form = cx.new(|cx| Form::new(spec, cx));
    vec![state("rows that pick something", move |_, _| form.clone())]
}

pub fn tables(_: &mut Window, cx: &mut App) -> Vec<State> {
    let row = |id: &'static str, name, title, host: &'static str, wrong| Record {
        id: id.into(),
        name,
        cells: vec![
            Field::new(format!("record hosts 1:{id} name"), say(cx, "名字", "Name"), Control::Text { value: title, placeholder: "".into() }),
            Field::new(format!("record hosts 1:{id} host"), say(cx, "地址", "Address"), Control::Text { value: host.into(), placeholder: "".into() }).wrong(wrong),
        ],
    };
    let rows = vec![
        row("a", say(cx, "1 · 机房", "1 · Rack"), say(cx, "机房", "Rack"), "10.0.0.8", "".into()),
        row("b", say(cx, "2 · 家里", "2 · Home"), say(cx, "家里", "Home"), "", say(cx, "还没填", "Not filled in yet")),
    ];
    let spec = FormSpec {
        name: say(cx, "连接", "Connections"),
        search: false,
        sections: vec![Section {
            title: "".into(),
            hint: "".into(),
            fields: vec![
                Field::new("key", say(cx, "访问密钥", "Access key"), Control::Credential { kept: Some(true), placeholder: "".into(), revision: 0 }),
                Field::new("spare", say(cx, "备用密钥", "Spare key"), Control::Credential { kept: Some(false), placeholder: "".into(), revision: 0 })
                    .wrong(say(cx, "没存上，按回车再试", "Not saved. Press Enter to try again")),
                Field::new("hosts", say(cx, "主机", "Hosts"), Control::Records { rows, min: 1, max: 4, sortable: true, changed: true })
                    .wrong(say(cx, "有 1 处要改，改好就存", "1 thing to fix before it saves")),
            ],
        }],
    };
    let form = cx.new(|cx| Form::new(spec, cx));
    vec![state("rows with several cells", move |_, _| form.clone())]
}
