use fuyu_contracts_plugins::commands::{Command, CommandsV1};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Action, Clock, IconSource, Trail};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::timer::{After, Cancel, TimerV1};
use fuyu_system_input::hotkey::{HotkeyV1, Register, Unregister};

use crate::shoot::Mode;
use crate::{Act, Screenshot};

pub const DELAY: &str = "delay";
pub const PRINT_SCREEN: &str = "printscreen";
pub const PLUGIN: &str = "@fuyu/screenshot";
const DELAYS: [u64; 3] = [3, 5, 10];
const REGION: &str = "region";

impl Screenshot {
    pub(crate) fn ask_commands(&self, cx: &mut Cx<Act>) {
        let commands = cx.service::<CommandsV1>();
        cx.run(async move { commands.list(Caller::default(), ()).await }, Act::Commands);
        let stamp = self.actions.lock().next_stamp();
        let commands = cx.service::<CommandsV1>();
        cx.run(async move { commands.plugins(Caller::default(), ()).await }, move |plugins| Act::Plugins(stamp, plugins));
    }

    pub(crate) fn told_key(&mut self, commands: Result<Vec<Command>, Failure>) {
        let Ok(commands) = commands else { return };
        let region = commands.into_iter().find(|one| one.plugin == PLUGIN && one.id == REGION);
        self.region_key = region.and_then(|one| one.key);
    }

    pub(crate) fn delayed(&mut self, cx: &mut Cx<Act>) {
        if self.delay.is_some() {
            return self.cancel_delay(cx);
        }
        if self.current.is_some() || self.opening.is_some() {
            return;
        }
        let chosen: u64 = self.setting(cx, "delaySeconds");
        let seconds = if DELAYS.contains(&chosen) { chosen } else { DELAYS[0] };
        let millis = seconds * 1000;
        let due = cx.now_ms() + millis;
        self.delay = Some(due);
        let timer = cx.service::<TimerV1>();
        let after = After { id: DELAY.to_owned(), millis, notice: None };
        cx.run(async move { timer.after(Caller::default(), after).await }, Act::Counting);
        let trail = Trail {
            icon: Some(IconSource::Name("timer".to_owned())),
            time: Some(Clock::Countdown(due)),
            name: cx.t("delay.cancel").to_owned(),
            on: Action::of(&Act::CancelDelay),
            ttl_ms: millis + 1000,
            ..Trail::default()
        };
        cx.trail(DELAY, &trail);
    }

    pub(crate) fn counting(&mut self, set: Result<(), Failure>, cx: &mut Cx<Act>) {
        if let Err(failure) = set {
            self.delay = None;
            cx.hide_trail(DELAY);
            self.failed("notice.noTimer", &failure, cx);
        }
    }

    pub(crate) fn cancel_delay(&mut self, cx: &mut Cx<Act>) {
        if self.delay.take().is_none() {
            return;
        }
        cx.hide_trail(DELAY);
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.cancel(Caller::default(), Cancel { id: DELAY.to_owned() }).await.map(drop) });
    }

    pub(crate) fn due(&mut self, id: &str, cx: &mut Cx<Act>) {
        if id == DELAY && self.delay.take().is_some() {
            cx.hide_trail(DELAY);
            self.shoot(Mode::Region, cx);
        } else if let Some(run) = crate::actions::run_from_timer(id) {
            self.run_timed_out(run, cx);
        }
    }

    pub(crate) fn claim_print_screen(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.setting::<bool>(cx, "printScreen") && cx.system() == "windows";
        if wanted == self.print_screen {
            return;
        }
        self.print_screen = wanted;
        let hotkey = cx.service::<HotkeyV1>();
        if wanted {
            let register = Register { id: PRINT_SCREEN.to_owned(), accelerator: "PrintScreen".to_owned(), force: true };
            cx.run(async move { hotkey.register(Caller::default(), register).await }, Act::Claimed);
        } else {
            let unregister = Unregister { id: PRINT_SCREEN.to_owned() };
            cx.send(async move { hotkey.unregister(Caller::default(), unregister).await });
        }
    }

    pub(crate) fn claimed(&mut self, claimed: Result<(), Failure>, cx: &mut Cx<Act>) {
        if let Err(failure) = claimed {
            self.print_screen = false;
            self.failed("notice.noPrintScreen", &failure, cx);
        }
    }
}
