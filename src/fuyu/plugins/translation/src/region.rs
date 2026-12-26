use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::blob::{BlobV1, Id};
use fuyu_system_capture::pick::{Finish, Open, Picked, ScreenPickV1, Shot, Then, What};

use crate::{Act, Translation, Trouble};

const NO_PERMISSION: &str = "os-permission";

#[derive(Default)]
pub struct Region {
    opening: bool,
    session: Option<u64>,
}

impl Translation {
    pub(crate) fn pick(&mut self, cx: &mut Cx<Act>) {
        self.region.opening = true;
        let pick = cx.service::<ScreenPickV1>();
        let open = Open::new().with_quick(true);
        cx.run(async move { pick.open(Caller::default(), open).await }, |opened| Act::Opened(opened.map(|opened| opened.session)));
    }

    pub(crate) fn covered(&mut self, opened: Result<u64, Failure>, cx: &mut Cx<Act>) {
        let waited = std::mem::take(&mut self.region.opening);
        match opened {
            Ok(session) if waited => self.region.session = Some(session),
            Ok(_) => {}
            Err(failure) if failure.is("busy") => {}
            Err(failure) => {
                eprintln!("the screen was not covered: {}", failure.code);
                self.begin(true, cx);
                self.tell(&Trouble::Text(if failure.is(NO_PERMISSION) { "noPermission" } else { "noCover" }), cx);
            }
        }
    }

    fn close(session: u64, cx: &mut Cx<Act>) {
        let pick = cx.service::<ScreenPickV1>();
        cx.send(async move { pick.finish(Caller::default(), Finish::new(session, Then::Close)).await });
    }

    fn drop_shot(shot: &Shot, cx: &mut Cx<Act>) {
        let (blob, id) = (cx.service::<BlobV1>(), shot.blob);
        cx.send(async move { blob.release(Caller::default(), Id::new(id)).await.map(drop) });
    }

    pub(crate) fn picked(&mut self, picked: Picked, cx: &mut Cx<Act>) {
        let session = picked.session;
        let ours = self.region.session == Some(session) || std::mem::take(&mut self.region.opening);
        match picked.what {
            What::Done(shot) => {
                Self::close(session, cx);
                if ours {
                    self.region.session = None;
                    self.begin_from_screen(shot.blob, cx);
                } else {
                    Self::drop_shot(&shot, cx);
                }
            }
            What::Button { shot, .. } => {
                Self::close(session, cx);
                Self::drop_shot(&shot, cx);
            }
            What::Failed { reason, open, .. } => {
                eprintln!("the pick failed: {reason}");
                if ours {
                    self.region.session = open.then_some(session);
                    self.begin(true, cx);
                    self.tell(&Trouble::Text("noCover"), cx);
                }
            }
            What::Cancelled => self.region.session = self.region.session.filter(|current| *current != session),
            What::Color { .. } | What::Hints { .. } | What::Styled { .. } => {
                if ours {
                    self.region.session = Some(session);
                }
            }
            _ => {}
        }
    }
}
