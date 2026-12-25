use std::{any::Any, rc::Rc};

use gpui::{App, Global, InteractiveElement};
use gpui_base::input::Paste;

type Take = Rc<dyn Fn() -> Option<Box<dyn Any>>>;

struct Turns(Take);

impl Global for Turns {}

pub fn hold_while_pasting<Hold: 'static>(take: impl Fn() -> Option<Hold> + 'static, cx: &mut App) {
    cx.set_global(Turns(Rc::new(move || take().map(|hold| Box::new(hold) as Box<dyn Any>))));
}

pub(crate) trait InTurn: InteractiveElement + Sized {
    fn pasted_in_turn(self) -> Self {
        self.capture_action(|_: &Paste, _, cx| {
            let take = cx.try_global::<Turns>().map(|turns| Rc::clone(&turns.0));
            if let Some(hold) = take.and_then(|take| take()) {
                cx.defer(move |_| drop(hold));
            }
        })
    }
}

impl<Field: InteractiveElement> InTurn for Field {}
