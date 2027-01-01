use app_kernel::{Did, Status, Why};
use app_kit::Tone;

use crate::{Card, Word};

pub(crate) fn state(card: &Card) -> (Word, Tone, Option<&str>) {
    match &card.status {
        Status::Off { why } => match why {
            None | Some(Why::User) => (Word::StateOff, Tone::Dim, None),
            Some(Why::Paused) => (Word::StatePaused, Tone::Warn, None),
            Some(Why::Faults { detail }) => (Word::StateFaults, Tone::Danger, Some(detail)),
            Some(Why::Revoked { detail }) => (Word::StateRevoked, Tone::Danger, Some(detail)),
        },
        Status::NotNeeded if card.head_off => (Word::StateHeadOff, Tone::Dim, None),
        Status::NotNeeded => (Word::StateNotNeeded, Tone::Dim, None),
        Status::Running | Status::Idle if card.slowed => (Word::StateSlowed, Tone::Warn, None),
        Status::Idle => (Word::StateIdle, Tone::Good, None),
        Status::Starting => (Word::StateStarting, Tone::Info, None),
        Status::Running => (Word::StateRunning, Tone::Good, None),
        Status::Waiting { why } => (Word::StateWaiting, Tone::Warn, Some(why)),
        Status::Updating => (Word::StateUpdating, Tone::Info, None),
        Status::Broken { why } if why == Status::NODE_UNAVAILABLE => {
            (Word::NodeUnavailable, Tone::Warn, None)
        }
        Status::Broken { why } => (Word::StateBroken, Tone::Danger, Some(why)),
    }
}

pub(crate) fn did(did: Did) -> Word {
    match did {
        Did::OtherSecret => Word::DidOtherSecret,
        Did::Lent => Word::DidLent,
        Did::Notifications => Word::DidNotifications,
        Did::Clipboard => Word::DidClipboard,
        Did::Program => Word::DidProgram,
        Did::OutsideRead => Word::DidOutsideRead,
        Did::OutsideWrite => Word::DidOutsideWrite,
        Did::OutsideDelete => Word::DidOutsideDelete,
        Did::Domain => Word::DidDomain,
        Did::Approval => Word::DidApproval,
    }
}
