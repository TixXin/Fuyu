use super::*;

#[test]
fn a_folder_is_shown_by_its_last_two_names() {
    assert_eq!(short("/Users/me/plugins/target/fuyu/timer"), "…/fuyu/timer");
    assert_eq!(short(r"C:\plugins\fuyu\timer"), "…/fuyu/timer");
    assert_eq!(short("/timer"), "/timer");
}

#[test]
fn a_failure_is_told_before_what_went_well() {
    let clock = fuyu_api::Words::new("钟".into(), "Clock".into());
    let mut loaded = Loaded { done: vec![clock.clone()], ..Loaded::default() };
    assert_eq!(told(&Loaded::default(), Lang::Zh), None);
    assert_eq!(told(&loaded, Lang::En), Some(("Loaded Clock".into(), Tone::Good)));
    loaded.done.push(clock);
    assert_eq!(told(&loaded, Lang::Zh), Some(("加载好了 2 个插件".into(), Tone::Good)));
    loaded.failed = vec![("timer".into(), "no code".into())];
    assert_eq!(told(&loaded, Lang::Zh), Some(("timer 没加载上：no code".into(), Tone::Danger)));
}
