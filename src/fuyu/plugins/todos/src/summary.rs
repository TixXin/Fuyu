use fuyu_contracts_planner::notes::{Ask, Daily, NotesV1, Write};
use fuyu_plugin::view::Banner;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::timer::{After, TimerV1};

use crate::{Act, DIGEST_TIMER, RETRY_MS, Todos, digest, lock, now};

impl Todos {
    pub(crate) fn digest(&mut self, cx: &mut Cx<Act>) {
        let notes = cx.service::<NotesV1>();
        cx.run(async move { notes.get(Default::default(), Ask::default()).await }, Act::Noted);
    }

    pub(crate) fn noted(&mut self, result: Result<Daily, Failure>, cx: &mut Cx<Act>) {
        let daily = match result {
            Ok(daily) => daily,
            Err(failure) => return self.digest_failed(&failure, cx),
        };
        let options = digest::Options::read(cx);
        let clock = self.clock_time(now(cx));
        let (block, open) = {
            let core = lock(&self.core);
            (digest::build(&core.book.live, options, cx, &clock), core.book.open_count())
        };
        let Some(block) = block else {
            self.screen.problem = Some("digest.skipped");
            self.digest.written = lock(&self.core).book.today.clone();
            return;
        };
        let previous = options.replace.then(|| self.digest.block.clone());
        let (note, replaced) = digest::place(&daily.note, &block, previous.as_deref());
        let notes = cx.service::<NotesV1>();
        cx.run(
            async move {
                notes.set(Default::default(), Write { note: Some(note), append: None }).await?;
                Ok((block, replaced, open))
            },
            Act::Digested,
        );
    }

    pub(crate) fn digested(&mut self, result: Result<(String, bool, usize), Failure>, cx: &mut Cx<Act>) {
        let (block, replaced, open) = match result {
            Ok(done) => done,
            Err(failure) => return self.digest_failed(&failure, cx),
        };
        if matches!(self.screen.problem, Some("digest.failed" | "digest.skipped")) {
            self.screen.problem = None;
        }
        self.digest.block = block;
        self.digest.written = lock(&self.core).book.today.clone();
        if !cx.setting::<bool>("digestNotify") {
            return;
        }
        let body = if open == 0 {
            cx.t("digest.notify_done").to_owned()
        } else {
            cx.tf(if replaced { "digest.notify_replaced" } else { "digest.notify_written" }, &[("open", &open)])
        };
        let banner = Banner { title: cx.t("digest.notify_title").to_owned(), body, ttl_ms: 6_000, ..Banner::default() };
        cx.banner("digest", &banner);
    }

    pub(crate) fn digest_failed(&mut self, failure: &Failure, cx: &mut Cx<Act>) {
        eprintln!("the digest could not be written: {}", failure.code);
        self.screen.problem = Some("digest.failed");
        if cx.setting::<bool>("digestAuto") {
            let after = After { id: DIGEST_TIMER.into(), millis: RETRY_MS, notice: None };
            let timer = cx.service::<TimerV1>();
            cx.send(async move { timer.after(Default::default(), after).await });
        }
    }
}
