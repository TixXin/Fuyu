use fuyu_kernel::agent_approval::{
    audience::{asked_for, attend_gone, attend_report, attendants_can_answer, Audience, HostApprovalAttendance},
    Kind,
};
use plugin_base::{host_service, ServeError};

use crate::kernel::{self, outlet, settings::AGENT_APPROVAL_KEY};

pub(super) struct Desk;

impl Audience for Desk {
    fn island_open(&self) -> bool {
        kernel::shell::island_open()
    }

    fn wanted(&self) -> bool {
        super::switched_on()
            && asked_for(kernel::settings().text(AGENT_APPROVAL_KEY))
            && !outlet::paused()
            && !kernel::shell::game_quiet()
    }

    fn others_can_answer(&self, kind: Kind) -> bool {
        attendants_can_answer(kind)
    }
}

#[host_service("approvals.attend")]
fn attend_for_host(call: &plugin_base::Call, plugins: Vec<String>, seq: u64) -> Result<HostApprovalAttendance, ServeError> {
    let connection = call.connection_id();
    if call.peer_gone() {
        return Err(ServeError::new("peer-gone", "The plugin host is gone."));
    }
    let (first, attendance) = attend_report(connection, seq, plugins);
    if first {
        call.on_peer_gone(move || attend_gone(connection));
    }
    Ok(attendance)
}
