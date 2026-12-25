use fuyu_plugin::api::Caller;
use fuyu_plugin::view::button;
use fuyu_plugin::{Cx, Env, Failure, Node};
use fuyu_system_integration::notify::Access;
use fuyu_system_machine::process::{Output, Run};

use crate::uses::ProcessCalls;
use crate::{Act, MessagesPlugin};

const SCRIPT: &str = include_str!("repair-qq.ps1");
const PROGRAM: &str = "powershell.exe";

fn verdict(found: Result<Output, Failure>) -> &'static str {
    let Ok(output) = found else {
        return "repair.failed";
    };
    match output.stdout.trim() {
        "fine" => "repair.fine",
        "off" => "repair.off",
        "missing" => "repair.missing",
        "repaired" => "repair.repaired",
        _ => "repair.failed",
    }
}

impl MessagesPlugin {
    pub(crate) fn repair_button(&self, env: &Env) -> Option<Node> {
        let can = env.system() == "windows" && self.access == Some(Access::Allowed);
        let made = button(env.t("repair.start")).busy(self.repairing);
        can.then(|| made.on(Act::Repair).into())
    }

    pub(crate) fn repair(&mut self, cx: &mut Cx<Act>) {
        if std::mem::replace(&mut self.repairing, true) {
            return;
        }
        let process = cx.service::<ProcessCalls>();
        let args = ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", SCRIPT];
        let run = Run {
            program: PROGRAM.to_owned(),
            args: args.map(str::to_owned).to_vec(),
            ..Run::default()
        };
        cx.run(
            async move { process.run(Caller::default(), run).await },
            Act::Repaired,
        );
    }

    pub(crate) fn repaired(&mut self, found: Result<Output, Failure>, cx: &mut Cx<Act>) {
        self.repairing = false;
        self.say(cx.t(verdict(found)).to_owned(), cx);
    }
}
