use crate::tray::{CardOffer, MAX_CARDS, TooManyCards, shown_cards, turn_card};

fn names(plugins: &[&str]) -> Vec<String> {
    plugins.iter().map(|plugin| (*plugin).to_owned()).collect()
}

fn offers(plugins: &[&str]) -> Vec<CardOffer> {
    let offer = |plugin: String| CardOffer {
        plugin,
        empty: false,
    };
    names(plugins).into_iter().map(offer).collect()
}

#[test]
fn cards_are_off_until_the_user_turns_them_on() {
    assert!(shown_cards(&[], &offers(&["a"])).is_empty());
}

#[test]
fn cards_follow_the_order_they_were_turned_on_and_skip_gone_or_empty_ones() {
    let mut there = offers(&["a", "b", "c"]);
    there[2].empty = true;
    assert_eq!(
        shown_cards(&names(&["b", "gone", "c", "a"]), &there),
        ["b", "a"]
    );
}

#[test]
fn turning_a_card_on_puts_it_last_and_turning_it_off_takes_it_out() {
    let there = offers(&["a", "b"]);
    let turn = |opened: &[&str], plugin, on| turn_card(&names(opened), &there, plugin, on);
    assert_eq!(turn(&["a"], "b", true), Ok(names(&["a", "b"])));
    assert_eq!(turn(&["a", "b"], "a", true), Ok(names(&["b", "a"])));
    assert_eq!(turn(&["a", "b"], "a", false), Ok(names(&["b"])));
}

#[test]
fn a_fifth_card_waits_until_one_is_turned_off() {
    let there = offers(&["a", "b", "c", "d", "e"]);
    let four = names(&["a", "b", "c", "d"]);
    assert_eq!(turn_card(&four, &there, "e", true), Err(TooManyCards));
    assert_eq!(
        turn_card(&four, &there, "a", true),
        Ok(names(&["b", "c", "d", "a"]))
    );
    let three = turn_card(&four, &there, "b", false).expect("turning off always works");
    assert_eq!(
        turn_card(&three, &there, "e", true),
        Ok(names(&["a", "c", "d", "e"]))
    );
}

#[test]
fn a_plugin_that_is_gone_takes_up_no_room_and_never_more_than_four_show() {
    let there = offers(&["a", "b", "c", "e"]);
    let opened = names(&["a", "b", "c", "gone"]);
    let opened = turn_card(&opened, &there, "e", true).expect("the gone one is not counted");
    assert_eq!(shown_cards(&opened, &there), ["a", "b", "c", "e"]);
    let back = offers(&["a", "b", "c", "e", "gone"]);
    assert_eq!(shown_cards(&opened, &back).len(), MAX_CARDS);
}
