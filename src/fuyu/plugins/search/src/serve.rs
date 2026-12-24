use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::{SystemTime, UNIX_EPOCH};

use fuyu_contracts_search::search::{Done, Hit, Listed, MAX_RESULTS, Open, Pick, Query, SHOWN, Search};
use fuyu_contracts_search::source::{
    Answer, Change, Held, Id, Items, MAX_TEXT, RUN_MS, Ran, Run, SearchSource, Source, Who,
};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_base::timer::{Timer, Wait};
use fuyu_system_data::text::{MAX_TEXTS, Spelling, Text, Texts};

use crate::Act;
use crate::book::{Order, Shared, lock};
use crate::mine::Place;
use crate::own::{self, Runners};
use crate::rank::{rank, read};
use crate::readings::{others, together};

#[derive(Clone)]
pub struct Services {
    pub text: Arc<dyn Text>,
    pub timer: Arc<dyn Timer>,
    pub runners: Runners,
}

#[derive(Clone)]
pub struct Server {
    pub book: Shared,
    pub services: Services,
    pub handle: Handle<Act>,
}

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

struct Left<'a> {
    server: &'a Server,
    question: Option<u64>,
    run: Option<u64>,
}

impl Drop for Left<'_> {
    fn drop(&mut self) {
        let mut book = lock(&self.server.book);
        if let Some(run) = self.run {
            book.runs.remove(&run);
        }
        if let Some(question) = self.question.and_then(|number| Some((number, book.questions.remove(&number)?)))
            && question.1.is_open()
        {
            self.server.handle.post(Act::Stopped(question.0));
        }
    }
}

pub fn short(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn owner(caller: &Caller) -> Result<String, Failure> {
    let plugin = caller.plugin().map(ToString::to_string);
    plugin.ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "only a plugin has sources"))
}

pub struct Went {
    pub ran: Ran,
    pub opened: bool,
}

impl Server {
    async fn ready(&self) {
        poll_fn(|_| if lock(&self.book).loaded { Poll::Ready(()) } else { Poll::Pending }).await;
    }

    async fn spell(&self, texts: &[String]) -> Option<Vec<Spelling>> {
        let (mut asked, mut ends) = (Vec::with_capacity(texts.len()), Vec::with_capacity(texts.len()));
        for text in texts {
            asked.push(text.clone());
            asked.extend(others(text));
            ends.push(asked.len());
        }
        let all = self.pinyin(&asked).await?;
        let mut from = 0;
        Some(ends.into_iter().map(|end| together(&all[std::mem::replace(&mut from, end)..end])).collect())
    }

    async fn pinyin(&self, texts: &[String]) -> Option<Vec<Spelling>> {
        let mut all = Vec::with_capacity(texts.len());
        for some in texts.chunks(MAX_TEXTS) {
            match self.services.text.pinyin(Caller::default(), Texts { texts: some.to_vec() }).await {
                Ok(spelled) if spelled.len() == some.len() => all.extend(spelled),
                Ok(_) => return None,
                Err(failure) => {
                    eprintln!("the pinyin of a list is missing: {}", failure.code);
                    return None;
                }
            }
        }
        Some(all)
    }

    async fn keep(&self, order: Order) -> Result<Held, Failure> {
        let spelled = if order.unknown.is_empty() { None } else { self.spell(&order.unknown).await };
        let held = lock(&self.book).fill(order, spelled)?;
        self.handle.post(Act::Listed);
        Ok(held)
    }

    pub async fn put_own(self, source: Source, items: Items) -> Result<(), Failure> {
        let order = {
            let mut book = lock(&self.book);
            book.register(crate::PLUGIN_ID, source)?;
            let order = book.order_put(crate::PLUGIN_ID, items)?;
            if book.is_same(&order) {
                return Ok(());
            }
            order
        };
        self.keep(order).await.map(drop)
    }

    pub async fn go(&self, place: &Place, title: &str, action: &str, text: &str) -> Result<Went, Failure> {
        if own::is_own(&place.who) {
            let opened = own::run(&self.services.runners, place).await?;
            return Ok(Went { ran: Ran::default(), opened });
        }
        let run = {
            let mut book = lock(&self.book);
            if book.find(&place.who).is_none() || !book.is_on(&place.who.plugin) {
                return Err(Failure::new(Failure::NOT_FOUND, format!("{} is not there or is off", place.who.plugin)));
            }
            let run = book.number();
            book.runs.insert(run, (place.who.clone(), None));
            run
        };
        let _left = Left { server: self, question: None, run: Some(run) };
        self.handle.post(Act::Tell(Run {
            run,
            plugin: place.who.plugin.clone(),
            source: place.who.source.clone(),
            item: place.id.clone(),
            title: title.to_owned(),
            action: action.to_owned(),
            text: text.to_owned(),
        }));
        let mut timer = pin!(self.services.timer.wait(Caller::default(), Wait { millis: u64::from(RUN_MS) }));
        let mut ticking = true;
        let ran = poll_fn(|cx| {
            let ran = lock(&self.book).runs.get_mut(&run).and_then(|(_, ran)| ran.take());
            if ran.is_some() {
                return Poll::Ready(ran);
            }
            if ticking && let Poll::Ready(over) = timer.as_mut().poll(cx) {
                ticking = false;
                if over.is_ok() {
                    return Poll::Ready(None);
                }
            }
            Poll::Pending
        });
        let ran = ran.await.ok_or_else(|| Failure::new(Failure::TIMEOUT, "no answer within 10 seconds"))?;
        match ran.problem {
            Some(problem) => Err(Failure::new("failed", problem)),
            None => Ok(Went { ran, opened: false }),
        }
    }

    async fn look(&self, request: Query) -> Vec<Hit> {
        self.ready().await;
        let (input, question) = {
            let mut book = lock(&self.book);
            let mut input = read(&book, &short(&request.text));
            if request.only.is_some() {
                input.only = request.only;
            }
            let question = if input.keyword.is_none() { book.begin(&input.text, input.only.as_ref()) } else { None };
            (input, question)
        };
        let _left = Left { server: self, question, run: None };
        if let Some(number) = question {
            self.handle.post(Act::Ask(number));
            let open = || lock(&self.book).questions.get(&number).is_some_and(super::book::Question::is_open);
            poll_fn(|_| if open() { Poll::Pending } else { Poll::Ready(()) }).await;
        }
        let limit = if request.limit == 0 { SHOWN } else { request.limit.min(MAX_RESULTS) };
        let book = lock(&self.book);
        let found = question.and_then(|number| book.questions.get(&number)).map_or(&[][..], |question| &question.found);
        let shown = rank(&book, &input, found, now(), limit as usize);
        shown.into_iter().map(|shown| Hit { who: shown.place.who, item: shown.item }).collect()
    }
}

impl SearchSource for Server {
    fn register(&self, caller: Caller, source: Source) -> Reply<'_, Held> {
        Box::pin(async move {
            self.ready().await;
            let held = lock(&self.book).register(&owner(&caller)?, source)?;
            self.handle.post(Act::Listed);
            Ok(held)
        })
    }

    fn put(&self, caller: Caller, request: Items) -> Reply<'_, Held> {
        Box::pin(async move {
            self.ready().await;
            let order = lock(&self.book).order_put(&owner(&caller)?, request)?;
            self.keep(order).await
        })
    }

    fn change(&self, caller: Caller, request: Change) -> Reply<'_, Held> {
        Box::pin(async move {
            self.ready().await;
            let order = lock(&self.book).order_change(&owner(&caller)?, request)?;
            self.keep(order).await
        })
    }

    fn remove(&self, caller: Caller, request: Id) -> Reply<'_, bool> {
        Box::pin(async move {
            self.ready().await;
            let gone = lock(&self.book).remove(&Who::new(owner(&caller)?, request.id));
            self.handle.post(Act::Listed);
            Ok(gone)
        })
    }

    fn answer(&self, caller: Caller, request: Answer) -> Reply<'_, bool> {
        Box::pin(async move {
            let who = Who::new(owner(&caller)?, request.source);
            let wanted = lock(&self.book).answer(request.query, &who, request.items, request.problem);
            if wanted {
                self.handle.post(Act::Answered(request.query));
            }
            Ok(wanted)
        })
    }

    fn ran(&self, caller: Caller, request: Ran) -> Reply<'_, bool> {
        Box::pin(async move {
            let plugin = owner(&caller)?;
            let mut book = lock(&self.book);
            let Some((_, ran)) = book.runs.get_mut(&request.run).filter(|(who, _)| who.plugin == plugin) else {
                return Ok(false);
            };
            *ran = Some(request);
            self.handle.post(Act::Woken);
            Ok(true)
        })
    }
}

impl Search for Server {
    fn open(&self, _caller: Caller, request: Open) -> Reply<'_, ()> {
        Box::pin(async move {
            self.handle.post(Act::OpenWith(short(&request.text)));
            Ok(())
        })
    }

    fn sources(&self, _caller: Caller, (): ()) -> Reply<'_, Vec<Listed>> {
        Box::pin(async move {
            self.ready().await;
            let book = lock(&self.book);
            let mut all: Vec<Listed> = book
                .live()
                .map(|kept| Listed {
                    who: kept.who.clone(),
                    title: kept.source.title.clone(),
                    icon: kept.source.icon.clone(),
                    keyword: if book.has_keyword(kept) { kept.source.keyword.clone() } else { String::new() },
                    order: kept.source.order,
                    count: kept.held().count,
                    asks: kept.source.asks.is_some(),
                    problem: kept.problem.clone(),
                })
                .collect();
            all.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.who.cmp(&b.who)));
            Ok(all)
        })
    }

    fn query(&self, _caller: Caller, request: Query) -> Reply<'_, Vec<Hit>> {
        Box::pin(async move { Ok(self.look(request).await) })
    }

    fn run(&self, _caller: Caller, request: Pick) -> Reply<'_, Done> {
        Box::pin(async move {
            self.ready().await;
            let place = Place { who: request.who, id: request.item };
            let went = self.go(&place, &request.title, &request.action, &short(&request.text)).await?;
            self.handle.post(Act::Used(place));
            Ok(Done { message: went.ran.message, page: went.ran.page })
        })
    }
}
