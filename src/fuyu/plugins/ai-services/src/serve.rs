use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use fuyu_contracts_ai::ai::{Ai, Ask, Choice, Piece, Status, Which};
use fuyu_contracts_ai::direction::{AUTO, languages_of, translate, translate_keeping_auto};
use fuyu_contracts_ai::engines::{Answer, Engine as Offered, Id, Job, TAKE_WITHIN_MS, Taken, TranslatorEngines, Wanted, Work};
use fuyu_contracts_ai::translator::{Engine, Engines, MAX_CHARS, Name, Rewrite, Task, Translate, Translated, Translator};
use fuyu_contracts_ai::codes;
use fuyu_plugin::Handle;
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_system_base::timer::Wait as Sleep;

use crate::Act;
use crate::choices::{Choices, Effort, Pick, Purpose};
use crate::conversation::{instructed, turns};
use crate::keys;
use crate::prompts;
use crate::providers::{PROVIDERS, Provider, find};
use crate::redact::reason;
use crate::registry::{Refusal, Registry, Stage};
use crate::talk::{Host, Wait, once, stream, target};
use crate::trouble::{Trouble, Words};

#[derive(Clone)]
pub struct Desk {
    pub host: Host,
    pub words: Arc<Words>,
    pub choices: Arc<Mutex<Choices>>,
    pub registry: Arc<Mutex<Registry>>,
    pub handle: Handle<Act>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Engaged {
    Own(&'static Provider),
    Added { plugin: String, name: String, rewrites: bool, model: Option<String> },
}

impl Desk {
    pub fn choices(&self) -> Choices {
        lock(&self.choices).clone()
    }

    fn pick(&self, purpose: Purpose, choice: Option<&Choice>) -> Pick {
        lock(&self.choices).pick(purpose, choice)
    }

    fn engaged(&self, pick: &Pick) -> Result<Engaged, Failure> {
        if let Some(provider) = find(&pick.engine) {
            return Ok(Engaged::Own(provider));
        }
        let registry = lock(&self.registry);
        let added = registry.find(&pick.engine).ok_or_else(|| self.words.failure(&Trouble::new(codes::ENGINE_GONE), &pick.engine))?;
        Ok(Engaged::Added {
            plugin: added.plugin.clone(),
            name: self.words.of_two(&added.engine.name),
            rewrites: added.engine.rewrites,
            model: pick.model.clone().or_else(|| added.engine.model.clone()),
        })
    }

    pub async fn translated(&self, request: Translate) -> Result<Translated, Failure> {
        let text = self.checked(&request.text)?;
        if request.direction != AUTO && languages_of(&request.direction).is_none() {
            return Err(self.words.failure(&Trouble::new(codes::DIRECTION), ""));
        }
        let pick = self.pick(Purpose::Translate, request.choice.as_ref());
        let text = match self.engaged(&pick)? {
            Engaged::Own(provider) => {
                let name = self.words.provider(provider);
                let choices = self.choices();
                let target = target(&self.host, provider, &choices, &pick).await.map_err(|trouble| self.words.failure(&trouble, &name))?;
                let (target, name) = (&target, name.as_str());
                translate(text, &request.direction, |text, direction| async move {
                    let instruction = prompts::translate(&direction).unwrap_or_default();
                    once(&self.host, target, &instructed(instruction, &text)).await.map_err(|trouble| self.words.failure(&trouble, name))
                })
                .await?
            }
            Engaged::Added { plugin, name, model, .. } => {
                let (plugin, name, engine, model) = (plugin.as_str(), name.as_str(), pick.engine.as_str(), &model);
                translate_keeping_auto(text, &request.direction, |text, direction| {
                    self.hand_out(plugin, name, engine, model.clone(), Work::translate(text, direction))
                })
                .await?
            }
        };
        Ok(Translated::new().with_text(text).with_engine(pick.engine))
    }

    fn checked<'a>(&self, text: &'a str) -> Result<&'a str, Failure> {
        let text = text.trim();
        let code = match text.chars().count() {
            0 => codes::EMPTY,
            count if count > MAX_CHARS => codes::TOO_LONG,
            _ => return Ok(text),
        };
        Err(self.words.failure(&Trouble::new(code), ""))
    }

    async fn rewritten(&self, request: Rewrite, out: Out<Piece>) -> Result<(), Failure> {
        let text = self.checked(&request.text)?;
        let prompt = request.prompt.as_deref();
        let instruction = prompts::rewrite(request.task, prompt, text).ok_or_else(|| self.words.failure(&Trouble::new(codes::PROMPT), ""))?;
        let pick = self.pick(Purpose::Ask, request.choice.as_ref());
        match self.engaged(&pick)? {
            Engaged::Own(provider) => {
                let name = self.words.provider(provider);
                let turns = instructed(instruction, text);
                let answered = async {
                    let target = target(&self.host, provider, &self.choices(), &pick).await?;
                    let _ = out.send(&Piece::from_engine(pick.engine.clone(), target.address.local));
                    stream(&self.host, &target, &turns, Wait::Whole, out).await
                };
                answered.await.map_err(|trouble| self.words.failure(&trouble, &name))
            }
            Engaged::Added { rewrites: false, name, .. } => Err(self.words.failure(&Trouble::new(Failure::UNSUPPORTED), &name)),
            Engaged::Added { plugin, name, model, .. } => {
                out.send(&Piece::from_engine(pick.engine.clone(), false))?;
                let prompt = prompts::custom(prompt).filter(|_| request.task == Task::Custom).map(str::to_owned);
                let work = Work::rewrite(text.to_owned(), request.task, prompt);
                let text = self.hand_out(&plugin, &name, &pick.engine, model, work).await?;
                out.send(&Piece::text(text))
            }
        }
    }

    async fn answered(&self, request: Ask, out: Out<Piece>) -> Result<(), Failure> {
        let turns = turns(&request).map_err(|trouble| self.words.failure(&trouble, ""))?;
        let pictures = turns.iter().any(|turn| !turn.pictures.is_empty());
        let purpose = if pictures { Purpose::Vision } else { Purpose::Ask };
        let pick = self.pick(purpose, request.choice.as_ref());
        let provider = match self.engaged(&pick)? {
            Engaged::Own(provider) => provider,
            Engaged::Added { name, .. } => return Err(self.words.failure(&Trouble::new(Failure::UNSUPPORTED), &name)),
        };
        let name = self.words.provider(provider);
        let answered = async {
            let target = target(&self.host, provider, &self.choices(), &pick).await?;
            let _ = out.send(&Piece::from_engine(pick.engine.clone(), target.address.local));
            stream(&self.host, &target, &turns, Wait::Conversation, out).await
        };
        answered.await.map_err(|trouble| self.words.failure(&trouble.about_an_answer(), &name))
    }

    async fn ready(&self, request: Which) -> Result<Status, Failure> {
        let purpose = if request.pictures { Purpose::Vision } else { Purpose::Ask };
        let pick = self.pick(purpose, request.choice.as_ref());
        let provider = match self.engaged(&pick) {
            Ok(Engaged::Own(provider)) => provider,
            Ok(Engaged::Added { .. }) => {
                return Ok(Status::new().with_engine(pick.engine).with_missing(Some(Failure::UNSUPPORTED.to_owned())));
            }
            Err(failure) => return Ok(Status::new().with_engine(pick.engine).with_missing(Some(failure.code))),
        };
        let choices = self.choices();
        let missing = |code: &str| Status::new().with_engine(pick.engine.clone()).with_missing(Some(code.to_owned())).with_pictures(pick.images);
        let address = match provider.address(&choices.custom_base_url) {
            Ok(address) => address,
            Err(code) => return Ok(missing(code)),
        };
        if let Err(code) = provider.model(pick.model.as_deref()) {
            return Ok(missing(code));
        }
        if !(provider.is_custom() && address.local) {
            let name = self.words.provider(provider);
            let keys = keys::names(&*self.host.secrets).await.map_err(|trouble| self.words.failure(&trouble, &name))?;
            if let Some(code) = keys::missing(&keys, provider.id) {
                return Ok(missing(code));
            }
        }
        Ok(Status::new().with_engine(pick.engine).with_ready(true).with_missing(None).with_local(address.local).with_pictures(pick.images))
    }

    async fn listed(&self) -> Engines {
        let keys = keys::names(&*self.host.secrets).await.unwrap_or_default();
        let choices = self.choices();
        let own = PROVIDERS.iter().filter(|provider| choices.is_enabled(provider.id)).map(|provider| {
            let model = provider.model(Some(choices.model(provider.id))).ok();
            let address = provider.address(&choices.custom_base_url).ok();
            let keyless = provider.is_custom() && address.as_ref().is_some_and(|address| address.local);
            Engine::new()
                .with_id(provider.id.to_owned())
                .with_name(self.words.both(provider))
                .with_ready(address.is_some() && model.is_some() && (keyless || keys::missing(&keys, provider.id).is_none()))
                .with_rewrites(true)
                .with_plugin(None)
                .with_model(model)
        });
        let mut engines: Vec<Engine> = own.collect();
        let chosen = choices.pick(Purpose::Translate, None).engine;
        for added in &lock(&self.registry).added {
            let engine = &added.engine;
            if !choices.is_enabled(&engine.id) || (added.gone && engine.id != chosen) {
                continue;
            }
            let model = Some(choices.model(&engine.id).to_owned()).filter(|model| !model.is_empty());
            engines.push(Engine::new()
                .with_id(engine.id.clone())
                .with_name(engine.name.clone())
                .with_ready(engine.ready && !added.gone)
                .with_rewrites(engine.rewrites)
                .with_plugin(Some(added.plugin.clone()))
                .with_model(model.or_else(|| engine.model.clone())));
        }
        Engines::new().with_engines(engines).with_chosen(chosen)
    }

    async fn hand_out(&self, plugin: &str, name: &str, engine: &str, model: Option<String>, work: Work) -> Result<String, Failure> {
        let job = lock(&self.registry).open(plugin, Taken::new(engine.to_owned(), work).with_model(model));
        let open = OpenJob { desk: self, job };
        self.handle.post(Act::Wanted(Wanted::new().with_job(job).with_engine(engine.to_owned())));
        let mut patience = self.host.timer.wait(Caller::default(), Sleep::new(TAKE_WITHIN_MS));
        let answer = poll_fn(|context| {
            let stage = lock(&self.registry).stage(job).cloned();
            match stage {
                Some(Stage::Done(answer)) => Poll::Ready(Some(answer)),
                Some(Stage::Taken) => Poll::Pending,
                Some(Stage::Waiting) => patience.as_mut().poll(context).map(|_| None),
                None => Poll::Ready(None),
            }
        })
        .await;
        drop(open);
        let Some(answer) = answer else {
            lock(&self.registry).set_gone(engine, true);
            self.handle.post(Act::EnginesChanged);
            return Err(self.words.failure(&Trouble::new(codes::ENGINE_GONE), name));
        };
        match answer.text.map(|text| text.trim().to_owned()) {
            Some(text) if !text.is_empty() => Ok(text),
            Some(_) => Err(self.words.failure(&Trouble::new(codes::NO_RESULT), name)),
            None => {
                let said = reason(answer.problem.unwrap_or_default().trim(), None);
                Err(self.words.failure(&Trouble { said, ..Trouble::new(codes::ENGINE_FAILED) }, name))
            }
        }
    }

    pub async fn try_out(&self, engine: String) -> Result<(), Failure> {
        let choice = Some(Choice::new(engine).with_model(None));
        self.translated(Translate::new("Hello".to_owned()).with_direction("en-zh".to_owned()).with_choice(choice)).await.map(drop)
    }

    pub fn effort_in_use(&self, engine: &str) -> Effort {
        self.pick(Purpose::Translate, Some(&Choice::new(engine.to_owned()).with_model(None))).effort
    }
}

struct OpenJob<'a> {
    desk: &'a Desk,
    job: u64,
}

impl Drop for OpenJob<'_> {
    fn drop(&mut self) {
        if lock(&self.desk.registry).close(self.job) {
            self.desk.handle.post(Act::Dropped(Job::new(self.job)));
        }
    }
}

impl Words {
    pub fn both(&self, provider: &Provider) -> Name {
        let [zh, en] = ["zh", "en"].map(|locale| Self::of(crate::TEXT, locale).provider(provider));
        Name::new().with_zh(zh).with_en(en)
    }
}

impl Ai for Desk {
    fn ask(&self, _caller: Caller, request: Ask, out: Out<Piece>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(self.answered(request, out))
    }

    fn status(&self, _caller: Caller, request: Which) -> BoxFuture<'_, Result<Status, Failure>> {
        Box::pin(self.ready(request))
    }
}

impl Translator for Desk {
    fn translate(&self, _caller: Caller, request: Translate) -> BoxFuture<'_, Result<Translated, Failure>> {
        Box::pin(self.translated(request))
    }

    fn rewrite(&self, _caller: Caller, request: Rewrite, out: Out<Piece>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(self.rewritten(request, out))
    }

    fn engines(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Engines, Failure>> {
        Box::pin(async move { Ok(self.listed().await) })
    }

    fn chosen(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Choice, Failure>> {
        let pick = self.pick(Purpose::Translate, None);
        let added = || lock(&self.registry).find(&pick.engine).and_then(|added| added.engine.model.clone());
        let own = || find(&pick.engine).and_then(|provider| provider.model).map(str::to_owned);
        let model = pick.model.clone().or_else(own).or_else(added);
        Box::pin(std::future::ready(Ok(Choice::new(pick.engine).with_model(model))))
    }
}

fn plugin_of(caller: &Caller) -> Result<&str, Failure> {
    caller.plugin().ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "only a plugin adds engines"))
}

impl TranslatorEngines for Desk {
    fn put(&self, caller: Caller, request: Offered) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let id = request.id.clone();
            match lock(&self.registry).put(plugin_of(&caller)?, request) {
                Ok(true) => self.handle.post(Act::EnginesChanged),
                Ok(false) => {}
                Err(Refusal::BadId) => return Err(Failure::new(Failure::BAD_PARAMS, "that cannot name an engine")),
                Err(Refusal::Theirs) => return Err(self.words.failure(&Trouble::new(codes::ENGINE_TAKEN), &id)),
                Err(Refusal::Full) => return Err(Failure::new("busy", "too many engines")),
            }
            Ok(())
        })
    }

    fn remove(&self, caller: Caller, request: Id) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let removed = lock(&self.registry).remove(plugin_of(&caller)?, &request.id);
            if removed {
                self.handle.post(Act::EnginesChanged);
            }
            Ok(removed)
        })
    }

    fn take(&self, caller: Caller, request: Job) -> BoxFuture<'_, Result<Taken, Failure>> {
        Box::pin(async move {
            let taken = lock(&self.registry).take(plugin_of(&caller)?, request.job);
            self.handle.post(Act::EnginesChanged);
            taken.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such job"))
        })
    }

    fn answer(&self, caller: Caller, request: Answer) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let wanted = lock(&self.registry).answer(plugin_of(&caller)?, request);
            self.handle.post(Act::Look);
            Ok(wanted)
        })
    }
}
