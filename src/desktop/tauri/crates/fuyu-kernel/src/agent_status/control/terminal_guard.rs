use super::l1::{find_summary, L1Channel, SessionContext};
use super::ControlDirs;

pub(super) const STATE_UNKNOWN_MESSAGE: &str = "the agent's state could not be read, so nothing was typed";
pub(super) const WAITING_MESSAGE: &str = "the agent is waiting for an approval or an answer, so nothing was typed";

pub(super) fn is_terminal(channel: &L1Channel) -> bool {
    matches!(channel, L1Channel::Tmux(_) | L1Channel::Wezterm(_) | L1Channel::Vscode(_))
}

pub(super) fn gate(ctx: &SessionContext) -> Result<(), (&'static str, &'static str)> {
    let Some(phase) = ctx.phase else {
        return Err(("SESSION_BUSY", STATE_UNKNOWN_MESSAGE));
    };
    super::busy_for(phase, ctx.closed, true)
        .map(|_| ())
        .map_err(|code| (code, WAITING_MESSAGE))
}

pub(super) fn refreshed(ctx: SessionContext, channel: &L1Channel, dirs: &ControlDirs<'_>, provider: &str, session_id: &str) -> SessionContext {
    if !is_terminal(channel) {
        return ctx;
    }
    let summary = find_summary(dirs.home, dirs.app, dirs.agent, provider, session_id);
    SessionContext {
        phase: summary.as_ref().map(|item| item.phase),
        closed: summary.as_ref().is_some_and(|item| item.closed),
        ..ctx
    }
}
