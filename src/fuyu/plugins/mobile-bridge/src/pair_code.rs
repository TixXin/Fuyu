use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::timer::Wait;
use fuyu_system_base::{Bytes, blob};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Made, Run};
use fuyu_system_input::clipboard::{Content, Data, Write};

use crate::address::endpoints;
use crate::pairing::{Desktop, TOKEN_MS, code};
use crate::qr::picture;
use crate::services::{BlobV1, ClipboardV1, ImageV1, TimerV1};
use crate::state::Shown;
use crate::{Act, MobileBridge};

impl MobileBridge {
    pub fn start_pairing(&mut self, cx: &mut Cx<Act>) {
        if !self.is_running() {
            return;
        }
        if self.run.port_trouble.is_some() {
            self.stop_listening(cx);
        }
        self.cancel_pairing(cx);
        let direct = self.config.lan && !endpoints(&self.run.here.cards, self.config.port).is_unreachable();
        self.run.no_address = !direct && self.relay_url().is_none();
        if self.run.no_address {
            return;
        }
        self.run.last_pairing += 1;
        let no = self.run.last_pairing;
        self.run.pairing = Some(no);
        self.sync_listen(cx);
        self.run.pairing_waits = self.run.asked_port.is_some();
        if !self.run.pairing_waits {
            self.go_on_pairing(cx);
        }
    }

    pub fn go_on_pairing(&mut self, cx: &mut Cx<Act>) {
        let Some(no) = self.run.pairing else { return };
        if self.relay_url().is_some() {
            self.open_pair_room(no, cx);
        } else {
            self.show_code(no, cx);
        }
    }

    pub fn show_code(&mut self, no: u64, cx: &mut Cx<Act>) {
        if self.run.pairing != Some(no) {
            return;
        }
        self.run.pairing = None;
        let Some(identity) = &self.live.identity else { return };
        let mut endpoints = self.endpoints();
        endpoints.relay = self.live.pair_room.as_ref().and_then(|room| self.relayed_in(&room.id));
        let Some((token, until)) = self.run.tokens.make(cx.now_ms()) else { return };
        let desktop = Desktop { id: &self.book.desktop_id, public: &identity.public, name: &self.config.name };
        let code = code(&desktop, &endpoints, &token, until);
        let drawn = picture(&code);
        self.run.shown = Some(Shown { no, code, until, picture: None, copied: false });
        if let Some(bytes) = drawn {
            let image = cx.service::<ImageV1>();
            let run = Run { source: Source::Bytes(Bytes(bytes)), steps: Vec::new(), format: None, quality: None, output: Default::default() };
            cx.run(async move { image.run(Caller::default(), run).await }, move |made| Act::Drawn { no, made });
        }
        let timer = cx.service::<TimerV1>();
        cx.run(async move { timer.wait(Caller::default(), Wait { millis: TOKEN_MS }).await }, move |_| Act::CodeOver(no));
    }

    pub fn drawn(&mut self, no: u64, made: Result<Made, Failure>, cx: &mut Cx<Act>) {
        let Some(id) = made.ok().and_then(|made| made.blob) else { return };
        match self.run.shown.as_mut().filter(|shown| shown.no == no) {
            Some(shown) => shown.picture = Some(id),
            None => release(id, cx),
        }
    }

    pub fn code_over(&mut self, no: u64, cx: &mut Cx<Act>) {
        if self.run.shown.as_ref().is_some_and(|shown| shown.no == no) {
            self.cancel_pairing(cx);
        }
    }

    pub fn hide_code(&mut self, cx: &mut Cx<Act>) {
        if let Some(id) = self.run.shown.take().and_then(|shown| shown.picture) {
            release(id, cx);
        }
    }

    pub fn cancel_pairing(&mut self, cx: &mut Cx<Act>) {
        self.run.pairing = None;
        self.run.pairing_waits = false;
        self.run.tokens.clear();
        self.hide_code(cx);
        self.close_pair_room(cx);
    }

    pub fn copy_code(&mut self, cx: &mut Cx<Act>) {
        let Some(shown) = &self.run.shown else { return };
        let no = shown.no;
        let content = Content { text: Some(Data::Inline(shown.code.clone())), ..Content::default() };
        let clipboard = cx.service::<ClipboardV1>();
        cx.run(async move { clipboard.write(Caller::default(), Write { content, unrecorded: true }).await }, move |done| Act::Copied {
            no,
            done: done.is_ok(),
        });
    }

    pub fn copied(&mut self, no: u64, done: bool) {
        if let Some(shown) = self.run.shown.as_mut().filter(|shown| shown.no == no) {
            shown.copied = done;
        }
    }
}

fn release(id: u64, cx: &mut Cx<Act>) {
    let blobs = cx.service::<BlobV1>();
    cx.send(async move { blobs.release(Caller::default(), blob::Id { id }).await.map(drop) });
}
