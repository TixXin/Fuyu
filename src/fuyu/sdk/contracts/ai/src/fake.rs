//! Fakes for tests of the plugins that use these contracts.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, Out};

use crate::ai::{Ai, Ask, Choice, Piece, Status, Which};
use crate::ask::{Open, QuickAsk};
use crate::codes;
use crate::engines::{self, Job, MAX_ENGINES, Taken, TranslatorEngines};
use crate::translator::{Engines, Rewrite, Translate, Translated, Translator};

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

const ENGINE: &str = "fake";

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

type Scripted = Result<Vec<String>, (Vec<String>, Failure)>;

fn play(scripted: Scripted, engine: &str, out: &Out<Piece>) -> Result<(), Failure> {
    let (pieces, failure) = match scripted {
        Ok(pieces) => (pieces, None),
        Err((pieces, failure)) => (pieces, Some(failure)),
    };
    out.send(&Piece::From { engine: engine.to_owned(), local: false })?;
    pieces.into_iter().try_for_each(|text| out.send(&Piece::Text { text }))?;
    failure.map_or(Ok(()), Err)
}

/// For tests of plugins that ask a model: it answers what was queued and remembers the questions.
/// With nothing queued it is not set up.
#[derive(Default)]
pub struct FakeAi {
    answers: Mutex<VecDeque<Scripted>>,
    asked: Mutex<Vec<Ask>>,
    status: Mutex<Option<Status>>,
}

impl FakeAi {
    /// Queue the answer of the next question.
    pub fn answer(&self, pieces: &[&str]) {
        lock(&self.answers).push_back(Ok(pieces.iter().map(|&piece| piece.to_owned()).collect()));
    }

    /// Queue an answer that breaks off after some pieces.
    pub fn fail(&self, pieces: &[&str], failure: Failure) {
        lock(&self.answers).push_back(Err((pieces.iter().map(|&piece| piece.to_owned()).collect(), failure)));
    }

    /// What `status` answers from here on.
    pub fn set_status(&self, status: Status) {
        *lock(&self.status) = Some(status);
    }

    /// Every question so far.
    pub fn asked(&self) -> Vec<Ask> {
        lock(&self.asked).clone()
    }
}

impl Ai for FakeAi {
    fn ask(&self, _caller: Caller, request: Ask, out: Out<Piece>) -> Answer<'_, ()> {
        Box::pin(async move {
            lock(&self.asked).push(request);
            let scripted = lock(&self.answers).pop_front();
            play(scripted.ok_or_else(|| Failure::new(codes::NO_KEY, "no key"))?, ENGINE, &out)
        })
    }

    fn status(&self, _caller: Caller, _request: Which) -> Answer<'_, Status> {
        Box::pin(async move {
            let ready = !lock(&self.answers).is_empty();
            let missing = (!ready).then(|| codes::NO_KEY.to_owned());
            let made = Status { engine: ENGINE.to_owned(), ready, missing, ..Status::default() };
            Ok(lock(&self.status).clone().unwrap_or(made))
        })
    }
}

/// For tests of plugins that translate: every translation is the direction in brackets and the text,
/// unless something else was queued.
#[derive(Default)]
pub struct FakeTranslator {
    answers: Mutex<VecDeque<Scripted>>,
    translated: Mutex<Vec<Translate>>,
    rewritten: Mutex<Vec<Rewrite>>,
    engines: Mutex<Engines>,
}

impl FakeTranslator {
    /// Queue the answer of the next translation or rewrite; a translation joins the pieces.
    pub fn answer(&self, pieces: &[&str]) {
        lock(&self.answers).push_back(Ok(pieces.iter().map(|&piece| piece.to_owned()).collect()));
    }

    /// Queue a failure.
    pub fn fail(&self, failure: Failure) {
        lock(&self.answers).push_back(Err((Vec::new(), failure)));
    }

    /// What `engines` and `chosen` answer from here on.
    pub fn set_engines(&self, engines: Engines) {
        *lock(&self.engines) = engines;
    }

    /// Every translation asked for so far.
    pub fn translated(&self) -> Vec<Translate> {
        lock(&self.translated).clone()
    }

    /// Every rewrite asked for so far.
    pub fn rewritten(&self) -> Vec<Rewrite> {
        lock(&self.rewritten).clone()
    }

    fn engine(&self, choice: Option<&Choice>) -> String {
        let chosen = lock(&self.engines).chosen.clone();
        choice.map(|choice| choice.engine.clone()).filter(|id| !id.is_empty()).unwrap_or(chosen)
    }
}

impl Translator for FakeTranslator {
    fn translate(&self, _caller: Caller, request: Translate) -> Answer<'_, Translated> {
        Box::pin(async move {
            let engine = self.engine(request.choice.as_ref());
            let echo = format!("[{}]{}", request.direction, request.text);
            lock(&self.translated).push(request);
            let scripted = lock(&self.answers).pop_front().unwrap_or(Ok(vec![echo]));
            scripted.map(|pieces| Translated { text: pieces.concat(), engine }).map_err(|(_, failure)| failure)
        })
    }

    fn rewrite(&self, _caller: Caller, request: Rewrite, out: Out<Piece>) -> Answer<'_, ()> {
        Box::pin(async move {
            let engine = self.engine(request.choice.as_ref());
            let echo = request.text.clone();
            lock(&self.rewritten).push(request);
            play(lock(&self.answers).pop_front().unwrap_or(Ok(vec![echo])), &engine, &out)
        })
    }

    fn engines(&self, _caller: Caller, _: ()) -> Answer<'_, Engines> {
        Box::pin(async move { Ok(lock(&self.engines).clone()) })
    }

    fn chosen(&self, _caller: Caller, _: ()) -> Answer<'_, Choice> {
        Box::pin(async move {
            let engines = lock(&self.engines);
            let model = engines.engines.iter().find(|one| one.id == engines.chosen).and_then(|one| one.model.clone());
            Ok(Choice { engine: engines.chosen.clone(), model })
        })
    }
}

#[derive(Default)]
struct Held {
    next: u64,
    engines: Vec<engines::Engine>,
    jobs: Vec<(u64, Taken)>,
    answers: Vec<engines::Answer>,
}

/// For tests of plugins that add an engine: queue a job with [`FakeTranslatorEngines::job`], then
/// tell the plugin about it with `fake.emit(TranslatorEnginesV1::wanted(), &wanted)`.
#[derive(Default)]
pub struct FakeTranslatorEngines(Mutex<Held>);

impl FakeTranslatorEngines {
    /// Queue a job; answers what the event `wanted` carries for it.
    pub fn job(&self, taken: Taken) -> engines::Wanted {
        let mut held = lock(&self.0);
        held.next += 1;
        let wanted = engines::Wanted { job: held.next, engine: taken.engine.clone() };
        held.jobs.push((wanted.job, taken));
        wanted
    }

    /// The engines added so far.
    pub fn engines(&self) -> Vec<engines::Engine> {
        lock(&self.0).engines.clone()
    }

    /// Every result given so far.
    pub fn answers(&self) -> Vec<engines::Answer> {
        lock(&self.0).answers.clone()
    }
}

impl TranslatorEngines for FakeTranslatorEngines {
    fn put(&self, _caller: Caller, request: engines::Engine) -> Answer<'_, ()> {
        Box::pin(async move {
            let mut held = lock(&self.0);
            held.engines.retain(|known| known.id != request.id);
            if held.engines.len() >= MAX_ENGINES {
                return Err(Failure::new(Failure::BAD_PARAMS, "too many engines"));
            }
            held.engines.push(request);
            Ok(())
        })
    }

    fn remove(&self, _caller: Caller, request: engines::Id) -> Answer<'_, bool> {
        Box::pin(async move {
            let mut held = lock(&self.0);
            let before = held.engines.len();
            held.engines.retain(|known| known.id != request.id);
            Ok(held.engines.len() < before)
        })
    }

    fn take(&self, _caller: Caller, request: Job) -> Answer<'_, Taken> {
        Box::pin(async move {
            let held = lock(&self.0);
            let found = held.jobs.iter().find(|(job, _)| *job == request.job);
            found.map(|(_, taken)| taken.clone()).ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such job"))
        })
    }

    fn answer(&self, _caller: Caller, request: engines::Answer) -> Answer<'_, bool> {
        Box::pin(async move {
            let mut held = lock(&self.0);
            let before = held.jobs.len();
            held.jobs.retain(|(job, _)| *job != request.job);
            let waited = held.jobs.len() < before;
            held.answers.push(request);
            Ok(waited)
        })
    }
}

/// For tests of plugins that hand text to quick ask: it remembers what it was given.
#[derive(Default)]
pub struct FakeAsk(Mutex<Vec<Open>>);

impl FakeAsk {
    /// Every time quick ask was opened.
    pub fn opened(&self) -> Vec<Open> {
        lock(&self.0).clone()
    }
}

impl QuickAsk for FakeAsk {
    fn open(&self, _caller: Caller, request: Open) -> Answer<'_, ()> {
        lock(&self.0).push(request);
        Box::pin(async { Ok(()) })
    }
}
