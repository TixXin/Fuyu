use fuyu_contracts_ai::ai::{AiV1, Status, Which};
use fuyu_contracts_capture::actions::{Run as ActionRun, ScreenshotActionsV1};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Cx, Failure};

use crate::capture::{
    ACTION_ID, ActionOutcome, OcrOutcome, PLUGIN_ID, PendingBlob, ShotSession, ShotSource,
    ShotStage, close_pick, consent_key, handle_screenshot_action, needs_image_consent, open_pick,
    prepare_blob_image, read_blob_text, release_shot, remember_consent, toolbar_actions,
};
use crate::conversation::AskFailure;
use crate::services::{
    AskBlobV1, AskImageV1, AskIslandV1, AskOcrV1, AskScreenPickV1, PickedWhat, SlimPicked,
};
use crate::{Act, AskPlugin, InnerAct, surface};

impl AskPlugin {
    pub(crate) fn offer_screenshot_actions(cx: &mut Cx<Act>) {
        let actions = toolbar_actions(cx.t("shot.action").to_owned());
        let screenshots = cx.service::<ScreenshotActionsV1>();
        cx.send(async move { screenshots.set(Caller::default(), actions).await });
    }

    pub(crate) fn begin_shot(&mut self, pending: PendingBlob, cx: &mut Cx<Act>) {
        self.reset_session(false, cx);
        let shot_id = self.next_id();
        self.shot = Some(ShotSession {
            id: shot_id,
            stage: ShotStage::Checking {
                pending: Some(pending),
            },
            local: None,
        });
        let ai = cx.service::<AiV1>();
        cx.run(
            async move {
                ai.status(
                    Caller::default(),
                    Which {
                        pictures: true,
                        choice: None,
                    },
                )
                .await
            },
            move |status| Act::inner(InnerAct::ShotStatus(shot_id, status)),
        );
    }

    pub(crate) fn on_shot_status(
        &mut self,
        shot_id: u64,
        result: Result<Status, Failure>,
        cx: &mut Cx<Act>,
    ) {
        let Some(shot) = self.shot.as_mut().filter(|shot| shot.id == shot_id) else {
            return;
        };
        let pending = match &mut shot.stage {
            ShotStage::Checking { pending } => pending.take(),
            _ => None,
        };
        let Some(pending) = pending else {
            return;
        };
        match result {
            Err(failure) => {
                Self::release_blob(pending.id, cx);
                shot.stage = ShotStage::Setup(AskFailure::of(&failure));
            }
            Ok(status) => {
                if let Some(problem) = AskFailure::from_status(&status) {
                    Self::release_blob(pending.id, cx);
                    shot.stage = ShotStage::Setup(problem);
                    return;
                }
                shot.local = Some(status.local);
                if !status.pictures {
                    shot.stage = ShotStage::Reading {
                        pending: pending.clone(),
                    };
                    let ocr = cx.service::<AskOcrV1>();
                    let blobs = cx.service::<AskBlobV1>();
                    cx.run(
                        async move { read_blob_text(ocr, blobs, pending.id).await },
                        move |done| Act::inner(InnerAct::ShotOcrDone(shot_id, done)),
                    );
                    return;
                }
                let key = consent_key(&status.engine, &self.custom_host);
                if needs_image_consent(status.pictures, status.local, &key, &self.consented) {
                    let host = (status.engine == "custom" && !self.custom_host.is_empty())
                        .then(|| self.custom_host.clone());
                    shot.stage = ShotStage::Consent {
                        pending,
                        engine: status.engine,
                        host,
                        key,
                    };
                } else {
                    self.encode_shot_image(shot_id, pending, cx);
                }
            }
        }
    }

    pub(crate) fn encode_shot_image(
        &mut self,
        shot_id: u64,
        pending: PendingBlob,
        cx: &mut Cx<Act>,
    ) {
        if let Some(shot) = self.shot.as_mut().filter(|shot| shot.id == shot_id) {
            shot.stage = ShotStage::Checking {
                pending: Some(pending.clone()),
            };
        }
        let image = cx.service::<AskImageV1>();
        let blobs = cx.service::<AskBlobV1>();
        cx.run(
            async move { prepare_blob_image(image, blobs, pending).await },
            move |done| Act::inner(InnerAct::ShotImageReady(shot_id, done)),
        );
    }

    pub(crate) fn on_shot_image_ready(
        &mut self,
        shot_id: u64,
        result: Result<u64, (PendingBlob, Failure)>,
        cx: &mut Cx<Act>,
    ) {
        let Some(shot) = self.shot.as_mut().filter(|shot| shot.id == shot_id) else {
            if let Ok(blob) = result {
                Self::release_blob(blob, cx);
            } else if let Err((pending, _)) = result {
                Self::release_blob(pending.id, cx);
            }
            return;
        };
        match result {
            Ok(blob) => {
                shot.stage = ShotStage::Ready(ShotSource::Image { blob });
            }
            Err((pending, _)) => {
                shot.stage = ShotStage::Reading {
                    pending: pending.clone(),
                };
                let ocr = cx.service::<AskOcrV1>();
                let blobs = cx.service::<AskBlobV1>();
                cx.run(
                    async move { read_blob_text(ocr, blobs, pending.id).await },
                    move |done| Act::inner(InnerAct::ShotOcrDone(shot_id, done)),
                );
            }
        }
    }

    pub(crate) fn on_shot_ocr_done(&mut self, shot_id: u64, outcome: OcrOutcome) {
        let Some(shot) = self.shot.as_mut().filter(|shot| shot.id == shot_id) else {
            return;
        };
        shot.stage = match outcome {
            OcrOutcome::Text { text, chars } => ShotStage::Ready(ShotSource::Text { text, chars }),
            OcrOutcome::Empty => ShotStage::Nothing,
            OcrOutcome::NoLanguage => ShotStage::Unreadable {
                no_language: true,
                detail: String::new(),
            },
            OcrOutcome::Failed(detail) => ShotStage::Unreadable {
                no_language: false,
                detail,
            },
        };
    }

    pub(crate) fn allow_shot_image(&mut self, cx: &mut Cx<Act>) {
        let Some(shot) = &mut self.shot else {
            return;
        };
        let shot_id = shot.id;
        let ShotStage::Consent { pending, key, .. } = &shot.stage else {
            return;
        };
        let (pending, key) = (pending.clone(), key.clone());
        remember_consent(&mut self.consented, &key);
        self.encode_shot_image(shot_id, pending, cx);
    }

    pub(crate) fn shot_text_only(&mut self, cx: &mut Cx<Act>) {
        let Some(shot) = &mut self.shot else {
            return;
        };
        let shot_id = shot.id;
        let ShotStage::Consent { pending, .. } = &shot.stage else {
            return;
        };
        let pending = pending.clone();
        shot.stage = ShotStage::Reading {
            pending: pending.clone(),
        };
        let ocr = cx.service::<AskOcrV1>();
        let blobs = cx.service::<AskBlobV1>();
        cx.run(
            async move { read_blob_text(ocr, blobs, pending.id).await },
            move |done| Act::inner(InnerAct::ShotOcrDone(shot_id, done)),
        );
    }

    pub(crate) fn ask_preset(&mut self, key: &str, cx: &mut Cx<Act>) {
        let ready = self
            .shot
            .as_ref()
            .is_some_and(|shot| matches!(shot.stage, ShotStage::Ready(_)));
        if !ready || !self.turns.is_empty() || self.is_busy() {
            return;
        }
        let question = cx.t(key).to_owned();
        self.start_ask(question, Vec::new(), cx);
    }

    pub(crate) fn on_run_screenshot_action(&mut self, run: ActionRun, cx: &mut Cx<Act>) {
        if !run.is_for(PLUGIN_ID, ACTION_ID) {
            return;
        }
        self.reset_session(false, cx);
        let shot_id = self.next_id();
        self.shot = Some(ShotSession {
            id: shot_id,
            stage: ShotStage::Checking { pending: None },
            local: None,
        });
        let image = cx.service::<AskImageV1>();
        let screenshots = cx.service::<ScreenshotActionsV1>();
        let ai = cx.service::<AiV1>();
        let island = cx.service::<AskIslandV1>();
        let wording = cx.t("shot.unreadable").to_owned();
        cx.run(
            handle_screenshot_action(run, image, screenshots, ai, island, wording),
            move |done| Act::inner(InnerAct::ActionPrepared(shot_id, done)),
        );
    }

    pub(crate) fn on_action_prepared(
        &mut self,
        shot_id: u64,
        outcome: ActionOutcome,
        cx: &mut Cx<Act>,
    ) {
        match outcome {
            ActionOutcome::Prepared { blob, status } => {
                if let Some(shot) = self.shot.as_mut().filter(|shot| shot.id == shot_id) {
                    shot.stage = ShotStage::Checking {
                        pending: Some(PendingBlob {
                            id: blob,
                            jpeg_ready: true,
                        }),
                    };
                    self.on_shot_status(shot_id, status, cx);
                } else {
                    Self::release_blob(blob, cx);
                }
            }
            ActionOutcome::Failed => {
                if self.shot.as_ref().map(|shot| shot.id) == Some(shot_id) {
                    self.shot = None;
                }
            }
        }
    }

    pub(crate) fn pick_screen(&mut self, cx: &mut Cx<Act>) {
        self.picking.opening = true;
        let pick = cx.service::<AskScreenPickV1>();
        cx.run(open_pick(pick), |opened| {
            Act::inner(InnerAct::PickOpened(opened))
        });
    }

    fn forget_if_hidden(&mut self, cx: &mut Cx<Act>) {
        if !cx.is_visible(&surface()) {
            self.reset_session(true, cx);
        }
    }

    pub(crate) fn on_pick_opened(&mut self, opened: Result<u64, Failure>, cx: &mut Cx<Act>) {
        let waited = std::mem::take(&mut self.picking.opening);
        match opened {
            Ok(session) if waited => self.picking.session = Some(session),
            Ok(_) => {}
            Err(failure) if failure.is("busy") => self.forget_if_hidden(cx),
            Err(failure) => {
                eprintln!("screen pick did not open: {}", failure.code);
                Self::open_island(cx);
                self.flash(cx.t("shot.noCover").to_owned(), Tone::Danger);
            }
        }
    }

    pub(crate) fn on_screen_picked(&mut self, picked: SlimPicked, cx: &mut Cx<Act>) {
        let session = picked.session;
        let ours =
            self.picking.session == Some(session) || std::mem::take(&mut self.picking.opening);
        match picked.what {
            PickedWhat::Done(shot) => {
                let pick = cx.service::<AskScreenPickV1>();
                cx.send(close_pick(pick, session));
                if ours {
                    self.picking.session = None;
                    Self::open_island(cx);
                    self.begin_shot(
                        PendingBlob {
                            id: shot.blob,
                            jpeg_ready: false,
                        },
                        cx,
                    );
                } else {
                    let blobs = cx.service::<AskBlobV1>();
                    cx.send(release_shot(blobs, shot));
                }
            }
            PickedWhat::Button { shot, .. } => {
                let pick = cx.service::<AskScreenPickV1>();
                cx.send(close_pick(pick, session));
                let blobs = cx.service::<AskBlobV1>();
                cx.send(release_shot(blobs, shot));
            }
            PickedWhat::Cancelled => {
                if ours {
                    self.picking.session = None;
                    self.forget_if_hidden(cx);
                }
            }
            PickedWhat::Failed { reason, open } => {
                eprintln!("screen pick failed: {reason}");
                if ours {
                    self.picking.session = open.then_some(session);
                    Self::open_island(cx);
                    self.flash(cx.t("shot.noCover").to_owned(), Tone::Danger);
                }
            }
            PickedWhat::Color { .. } | PickedWhat::Hints { .. } | PickedWhat::Styled { .. } => {
                if ours {
                    self.picking.session = Some(session);
                }
            }
        }
    }
}
