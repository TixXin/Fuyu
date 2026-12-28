use std::time::Duration;

use app_shell_core::popup::{COMES_BACK_MS, NotBack, WayBack};
use app_shell_native::{Panel, Reason};
use gpui::{App, Task};

pub(crate) fn hand_back(panel: &Panel, cx: &mut App) -> Task<Result<(), NotBack>> {
    if !panel.alive() || !panel.in_front() {
        return Task::ready(Ok(()));
    }
    let lender = panel.lender();
    panel.soon(|panel| panel.give_back_keyboard(Reason::Asked));
    let Some(lender) = lender else {
        return Task::ready(Err(NotBack::Gone));
    };
    let (panel, rest) = (panel.clone(), Duration::from_secs_f64(COMES_BACK_MS / 1000.0));
    let mut way = WayBack::new(true, None, Some(lender));
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(rest).await;
            if let Some(answer) = way.look(panel.came_back(lender).then_some(lender)) {
                return answer;
            }
        }
    })
}
