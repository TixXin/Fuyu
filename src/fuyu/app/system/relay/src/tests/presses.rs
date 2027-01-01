use super::*;

#[test]
fn a_press_in_the_head_lets_its_part_answer_once() {
    let home = Home::new();
    let gate = Arc::new(Chosen::default());
    let (relay, heard) = home.open_with(Duration::from_secs(20), gate);
    listen(&relay, "claudeCode");
    let sent = send(&home.0, &request("approval", "claudeCode", true, WAITS_FOR_A_COMMAND));
    let asked = asked(wait_for(&heard, "asked"));
    let shown = Shown::new(asked.id.clone(), asked.digest.clone());
    let press = |plugin: &str, shown: &Shown| caller(plugin).with_by_user(true).with_click(Some(Click::new(shown.seal())));
    let passed_on = || {
        let mut from = caller("@a/head").with_by_user(true);
        from.path.push(Arc::from("@a/b"));
        from
    };
    let allow = Respond::new(asked.id.clone(), asked.digest.clone(), Reply::Allow);
    let refused = |answer: Result<(), Failure>| answer.unwrap_err().code;
    assert_eq!(refused(relay.respond(&passed_on(), allow.clone())), code::NOT_USER);
    for wrong in [press("@c/d", &shown), press("@a/b", &shown), caller("@a/head").with_by_user(true)] {
        assert_eq!(refused(relay.by_press(&wrong, shown.clone())), code::NOT_USER);
    }
    let other = Shown::new(asked.id.clone(), "0".to_owned());
    assert_eq!(refused(relay.by_press(&press("@a/head", &other), other.clone())), code::UNKNOWN);
    relay.by_press(&press("@a/head", &shown), shown.clone()).unwrap();
    relay.0.presses.age_by(Duration::from_secs(11));
    assert_eq!(refused(relay.respond(&passed_on(), allow.clone())), code::NOT_USER);
    relay.by_press(&press("@a/head", &shown), shown).unwrap();
    relay.respond(&passed_on(), allow).unwrap();
    assert!(matches!(sent.join().unwrap(), Outcome::Answer(_)));
}
