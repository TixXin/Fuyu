use fuyu_contracts_agents::{Session, Status, jump::Landed};
use fuyu_contracts_search::source::{
    Change, Item, Items, MAX_ITEMS, Ran, Run, STALE, Source,
};
use fuyu_plugin::api::SmallMap;
use fuyu_plugin::{Cx, Env, Failure};

use crate::jump::{self, Said};
use crate::rules::folder_name;
use crate::services::SearchSourceV1;
use crate::{Act, Agents, book, serve};

pub const SOURCE: &str = "sessions";

const ORDER: i32 = 70;
const ID: usize = 200;
const TITLE: usize = 200;
const SUBTITLE: usize = 300;
const WORD: usize = 64;

#[derive(Default)]
pub struct Index {
    told: Option<Told>,
    busy: bool,
    forget: bool,
}

struct Told {
    mark: String,
    items: SmallMap<String, Item>,
}

pub fn label(agent: &str) -> &str {
    match agent {
        "claudeCode" => "Claude Code",
        "codex" => "Codex",
        "antigravity" => "Antigravity",
        "workbuddy" => "WorkBuddy",
        "dsh" => "DeepSeek Harness",
        "qoder" => "Qoder",
        "codebuddy" => "CodeBuddy",
        "qwen" => "Qwen Code",
        "trae" => "TRAE",
        "traeCn" => "TRAE CN",
        "zcode" => "ZCode",
        "kimiCode" => "Kimi Code",
        "mimo" => "MiMo Code",
        "grok" => "Grok CLI",
        "copilot" => "GitHub Copilot CLI",
        "droid" => "Droid",
        "cursor" => "Cursor",
        "doubao" => "Doubao",
        "hermes" => "Hermes",
        other => other,
    }
}

fn status(session: &Session) -> &'static str {
    match session.status {
        _ if session.ended => "status.ended",
        Status::Idle => "status.idle",
        Status::Working => "status.working",
        Status::Waiting => "status.waiting",
        Status::Done if session.your_turn => "status.yourTurn",
        Status::Done => "status.done",
        Status::Failed => "status.failed",
        _ => "status.idle",
    }
}

fn short(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn item(env: &Env, session: &Session) -> Option<Item> {
    let id = book::name(session);
    if id.chars().count() > ID {
        return None;
    }
    let agent = jump::agent_name(session);
    let folder = folder_name(&session.folder);
    let title = Some(jump::shown_title(session))
        .filter(|title| !title.is_empty())
        .unwrap_or(agent);
    let mut item = Item::new(id, short(title, TITLE));
    let parts: Vec<&str> = [agent, folder, env.t(status(session))]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    item.subtitle = short(&parts.join(" · "), SUBTITLE);
    item.words = [folder, agent]
        .into_iter()
        .filter(|word| !word.is_empty())
        .map(|word| short(word, WORD))
        .collect();
    Some(item)
}

fn items(env: &Env, listed: &[Session]) -> Vec<Item> {
    let open = listed
        .iter()
        .filter(|session| session.listed && (!session.ended || !session.link.is_empty()));
    open.filter_map(|session| item(env, session))
        .take(MAX_ITEMS)
        .collect()
}

fn mark(items: &[Item]) -> String {
    let text = serde_json::to_string(items).unwrap_or_default();
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{}-{hash:016x}", items.len())
}

impl Agents {
    pub(crate) fn index(&mut self, cx: &mut Cx<Act>) {
        if self.index.busy {
            return;
        }
        let items = items(cx, self.sent.as_deref().unwrap_or_default());
        let mark = mark(&items);
        if self
            .index
            .told
            .as_ref()
            .is_some_and(|told| told.mark == mark)
        {
            return;
        }
        let mut known: SmallMap<String, Item> = SmallMap::default();
        for item in &items {
            known.insert(item.id.clone(), item.clone());
        }
        let search = cx.service::<SearchSourceV1>();
        if let Some(before) = self.index.told.take() {
            let put = items
                .into_iter()
                .filter(|item| before.items.get(&item.id) != Some(item))
                .collect();
            let gone = before
                .items
                .into_entries()
                .into_iter()
                .map(|(id, _)| id)
                .filter(|id| known.get(id).is_none())
                .collect();
            let change = Change::new(SOURCE.into(), before.mark).with_mark(mark.clone()).with_put(put).with_gone(gone);
            cx.run(
                async move { search.change(Default::default(), change).await.map(drop) },
                Act::Indexed,
            );
        } else {
            let source = Source::new(SOURCE.into(), cx.t("search.title").to_owned())
                .with_icon("bot".into())
                .with_order(ORDER);
            let list = Items::new(SOURCE.into(), items).with_mark(mark.clone());
            let work = async move {
                if search.register(Default::default(), source).await?.mark != list.mark {
                    search.put(Default::default(), list).await?;
                }
                Ok(())
            };
            cx.run(work, Act::Indexed);
        }
        self.index.told = Some(Told { mark, items: known });
        self.index.busy = true;
    }

    pub(crate) fn reindex(&mut self, cx: &mut Cx<Act>) {
        if self.index.busy {
            self.index.forget = true;
            return;
        }
        self.index.told = None;
        self.index(cx);
    }

    pub(crate) fn indexed(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        self.index.busy = false;
        let forget = std::mem::take(&mut self.index.forget);
        match result {
            Ok(()) if !forget => self.index(cx),
            Err(failure) if !forget && failure.code != STALE => self.index.told = None,
            _ => self.reindex(cx),
        }
    }

    pub(crate) fn picked(&mut self, run: &Run, cx: &mut Cx<Act>) {
        let number = run.run;
        let picked = book::key_of(&run.item)
            .and_then(|key| serve::found(&self.shared, &key).map(|session| (key, session)));
        let Some((key, session)) = picked else {
            let problem = Some(cx.t("jump.gone").to_owned());
            Self::ran(
                Ran::new(number).with_problem(problem),
                cx,
            );
            return;
        };
        self.book.see(&key);
        self.refresh(cx);
        let terminals = cx.service::<fuyu_contracts_agents::jump::TerminalsV1>();
        let goto = jump::goto(&session);
        cx.run(
            async move { terminals.jump(Default::default(), goto).await },
            move |landed| Act::Landed(number, landed),
        );
    }

    pub(crate) fn landed(run: u64, landed: Result<Landed, Failure>, cx: &mut Cx<Act>) {
        let said = match landed {
            Ok(landed) => jump::said(&landed, cx),
            Err(failure) if failure.code == Failure::NOT_READY => {
                Said::Problem(cx.t("jump.noTerminals").to_owned())
            }
            Err(failure) => Said::Problem(failure.message),
        };
        let mut ran = Ran::new(run);
        match said {
            Said::Nothing => {}
            Said::Message(message) => ran.message = message,
            Said::Problem(problem) => ran.problem = Some(problem),
        }
        Self::ran(ran, cx);
    }

    fn ran(ran: Ran, cx: &mut Cx<Act>) {
        let search = cx.service::<SearchSourceV1>();
        cx.send(async move { search.ran(Default::default(), ran).await.map(drop) });
    }
}
