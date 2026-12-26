use fuyu_plugin::fake::LOCALES;
use fuyu_plugin::view::{Node, Tone};
use fuyu_plugin::{Point, Surface};
use fuyu_system_integration::notify::{Access, Notices, NotifyV1, Sender};
use messages::{Act, HEADER, NEW, UNREAD};
use serde_json::json;

use super::rig::{DISCORD, QQ, Rig, START, System, build, notice, page};

fn widget() -> Surface {
    Surface::new(Point::Widget, UNREAD)
}

fn header() -> Surface {
    Surface::new(Point::Header, HEADER)
}

fn in_locale(locale: &str, layout: &str) -> Rig {
    let system = System::default();
    system.notify.set_senders(vec![Sender {
        id: "Bare.App".into(),
        name: String::new(),
    }]);
    let mut rig = build(system, |fake| {
        let fake = fake.locale(locale).setting("layout", layout);
        fake.setting("discord", true).state(json!({
            "picked": [{ "id": "Slack.App", "name": "" }]
        }))
    });
    rig.there(&[]);
    rig
}

fn audit_all(rig: &mut Rig) {
    for surface in [page(), widget(), header()] {
        rig.fake.show(&surface);
        rig.fake.audit(&surface);
    }
}

#[test]
fn every_surface_reads_well_in_both_languages() {
    let long = "word ".repeat(2_000);
    let whole = "x".repeat(4_000);
    for locale in LOCALES {
        for layout in ["reader", "inbox"] {
            let mut rig = in_locale(locale, layout);
            audit_all(&mut rig);
            let many: Vec<_> = (0..40u32)
                .map(|at| {
                    let who = format!("Someone {at}");
                    let texts = [who.as_str(), if at % 2 == 0 { &long } else { &whole }];
                    let from = [QQ, DISCORD, "Slack.App"][at as usize % 3];
                    notice(at, from, START + u64::from(at), &texts)
                })
                .collect();
            rig.there(&many);
            rig.flash("Weixin.exe");
            audit_all(&mut rig);
            rig.fake.audit(&Surface::new(Point::Banner, NEW));
            let newest = rig.fake.plugin().told().messages[0].clone();
            rig.act(&Act::Choose(newest.source, newest.id));
            audit_all(&mut rig);
            rig.act(&Act::Panel(true));
            audit_all(&mut rig);
            for access in [Access::Undecided, Access::Denied, Access::Unsupported] {
                let told = Notices {
                    access,
                    notices: Vec::new(),
                };
                rig.fake.emit(NotifyV1::others(), &told);
                audit_all(&mut rig);
            }
            rig.fake.stop();
        }
    }
}

#[test]
fn an_app_without_a_name_goes_by_its_id() {
    let mut rig = in_locale("en", "reader");
    assert_eq!(rig.source("app:slack.app").name, "Slack.App");
    rig.act(&Act::Panel(true));
    let shown = rig.shown();
    assert!(shown.contains(&"Slack.App".to_owned()), "{shown:?}");
    assert!(shown.contains(&"Bare.App".to_owned()), "{shown:?}");
}

#[test]
fn the_small_widget_names_the_program_before_anything_else() {
    for (locale, wanted) in [("en", "WeChat: new"), ("zh-CN", "微信 新消息")] {
        let mut rig = in_locale(locale, "reader");
        rig.fake.show(&widget());
        rig.flash("Weixin.exe");
        assert_eq!(rig.fake.texts(&widget()), [wanted]);
    }
}

#[test]
fn the_bell_lights_up_and_opens_qq_then_wechat_then_the_others() {
    let mut rig = in_locale("en", "reader");
    rig.fake.show(&header());
    let bell = |rig: &mut Rig| {
        let Node::Button(bell) = rig.fake.render(&header()) else {
            panic!("the header is a button");
        };
        (bell.name.clone(), bell.tone, bell.on)
    };
    let opens = |source: Option<&str>| {
        fuyu_plugin::view::Action::of(&Act::Show(source.map(str::to_owned)))
    };
    let quiet = ("Messages".to_owned(), Tone::Plain, opens(None));
    assert_eq!(bell(&mut rig), quiet);
    rig.there(&[notice(1, DISCORD, START, &["Ann", "hi"])]);
    let lit = ("Messages, 1 unread".to_owned(), Tone::Accent, opens(Some("discord")));
    assert_eq!(bell(&mut rig), lit);
    rig.flash("Weixin.exe");
    assert_eq!(bell(&mut rig).2, opens(Some("wechat")));
    rig.there(&[
        notice(1, DISCORD, START, &["Ann", "hi"]),
        notice(2, QQ, START + 1, &["Bo", "hey"]),
    ]);
    assert_eq!(bell(&mut rig).2, opens(Some("qq")));
    rig.fake.click(&header(), "Messages, 2 unread");
    assert_eq!(rig.system.island.asked(), [Some("main".to_owned())]);
    rig.act(&Act::Clear(None));
    rig.flash("Weixin.exe");
    rig.act(&Act::See(None));
    assert_eq!(bell(&mut rig), quiet);
}
