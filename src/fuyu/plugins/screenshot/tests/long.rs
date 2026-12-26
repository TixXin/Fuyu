mod desk;

use desk::{Desk, area};
use fuyu_plugin::fake::Fake;
use fuyu_system_capture::pick::{Picked, ScreenPickV1, Then, What};
use screenshot::Screenshot;

fn rolling(desk: &Desk, fake: &mut Fake<Screenshot>) {
    fake.command("long");
    desk.done(fake);
}

fn told(fake: &mut Fake<Screenshot>, what: What) {
    fake.emit(ScreenPickV1::picked(), &Picked { session: 1001, what });
}

fn said(fake: &Fake<Screenshot>) -> String {
    fake.banner("card").map(|banner| banner.title).unwrap_or_default()
}

#[test]
fn the_long_command_chooses_an_area_and_then_scrolls_it() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("long");
    let open = desk.pick.opens().remove(0);
    assert!(open.quick && open.tools.is_empty() && open.buttons.is_empty());
    assert!(desk.pick.longs().is_empty());

    desk.done(&mut fake);
    assert!(desk.pick.finishes().iter().any(|finish| finish.then == Then::Close));
    let longs: Vec<_> = desk.pick.longs().iter().map(|long| long.area).collect();
    assert_eq!(longs, [area()]);
    assert!(desk.clipboard.content().image.is_none());

    let shot = desk.shot();
    told(&mut fake, What::Done(shot));
    assert!(desk.clipboard.content().image.is_some());
    assert!(desk.saved_paths().iter().any(|path| path.starts_with("history/")));
}

#[test]
fn the_long_button_of_the_toolbar_scrolls_the_chosen_area() {
    let desk = Desk::new();
    let mut fake = desk.start();
    fake.command("region");
    let buttons: Vec<_> = desk.pick.opens()[0].buttons.iter().map(|button| button.id.clone()).collect();
    assert!(buttons.contains(&"long".to_owned()));
    desk.press(&mut fake, "long");
    assert_eq!(desk.pick.longs().len(), 1);
    assert!(desk.clipboard.content().image.is_none());
}

#[test]
fn a_long_picture_asked_to_be_saved_goes_to_the_folder() {
    let desk = Desk::new();
    let mut fake = desk.start();
    rolling(&desk, &mut fake);
    let shot = desk.shot();
    told(&mut fake, What::Button { button: "save".to_owned(), shot });
    assert!(said(&fake).contains("已保存"), "{}", said(&fake));
    assert!(desk.clipboard.content().image.is_none());
}

#[test]
fn a_long_picture_that_cannot_be_saved_stays_in_the_history_or_on_the_clipboard() {
    let desk = Desk::new();
    let mut fake = desk.fake().setting("saveFolder", "relative").start();
    rolling(&desk, &mut fake);
    let shot = desk.shot();
    told(&mut fake, What::Button { button: "save".to_owned(), shot });
    assert_eq!(said(&fake), "没存上，长图先放进了截图历史");
    assert!(desk.saved_paths().iter().any(|path| path.starts_with("history/")));
    assert!(desk.clipboard.content().image.is_none());

    let desk = Desk::new();
    let mut fake = desk.fake().setting("saveFolder", "relative").setting("historyDays", 0).start();
    rolling(&desk, &mut fake);
    let shot = desk.shot();
    told(&mut fake, What::Button { button: "save".to_owned(), shot });
    assert_eq!(said(&fake), "没存上，长图复制到剪贴板了");
    assert!(desk.clipboard.content().image.is_some());
}

#[test]
fn a_long_picture_that_is_given_up_or_fails_leaves_nothing_behind() {
    let desk = Desk::new();
    let mut fake = desk.start();
    rolling(&desk, &mut fake);
    told(&mut fake, What::Cancelled);
    assert!(said(&fake).is_empty());
    assert!(desk.saved_paths().is_empty());

    rolling(&desk, &mut fake);
    fake.emit(ScreenPickV1::picked(), &Picked { session: 1002, what: What::Failed { reason: "no frame".to_owned(), open: false } });
    assert_eq!(said(&fake), "长截图没能开始");
}
