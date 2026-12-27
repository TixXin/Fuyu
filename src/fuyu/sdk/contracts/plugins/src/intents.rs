use std::{collections::VecDeque, path::PathBuf, sync::Mutex};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

pub const SERVICE: &str = "intents/v1";
pub const MAX_FILES: u32 = 256;
pub type BlobId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Files,
    Image,
    Url,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Files => "files",
            Self::Image => "image",
            Self::Url => "url",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Payload {
    Text(String),
    Files(Vec<PathBuf>),
    Image(BlobId),
    Url(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Find {
    pub kind: Kind,
    pub count: u32,
}

impl Find {
    pub fn check(self) -> Result<(), Failure> {
        if self.count == 1 || (self.kind == Kind::Files && (1..=MAX_FILES).contains(&self.count)) {
            Ok(())
        } else {
            Err(Failure::new(Failure::BAD_PARAMS, "invalid item count"))
        }
    }
}

fn valid_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else { return false };
    scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
        && !rest.is_empty()
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

impl Payload {
    pub fn query(&self) -> Result<Find, Failure> {
        let (kind, count) = match self {
            Self::Text(_) => (Kind::Text, 1),
            Self::Files(paths) if paths.iter().all(|path| !path.as_os_str().is_empty()) => {
                (Kind::Files, u32::try_from(paths.len()).unwrap_or(u32::MAX))
            }
            Self::Image(_) => (Kind::Image, 1),
            Self::Url(url) if valid_url(url) => (Kind::Url, 1),
            _ => return Err(Failure::new(Failure::BAD_PARAMS, "invalid payload")),
        };
        let find = Find { kind, count };
        find.check()?;
        Ok(find)
    }
}

/// 同一次查找的候选共用一个票号，只能选中一次。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub plugin: String,
    pub command: String,
    pub title: String,
    pub ticket: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispatch {
    pub target: Target,
    pub payload: Payload,
}

/// 命令已收到。具体业务的结果由接收者负责。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub plugin: String,
    pub command: String,
}

service! {
    pub trait Intents as IntentsV1 = "intents/v1" {
        async fn find(Find) -> Vec<Target>;
        async fn dispatch(Dispatch) -> Receipt;
    }
}

struct Candidate {
    target: Target,
    gone: bool,
}

#[derive(Default)]
struct Offer {
    next: u64,
    pending: VecDeque<(u64, String, Find, Vec<Candidate>)>,
}

/// 只保留每个发送者最近的查找，避免取消选择留下无限多的票。
#[derive(Default)]
pub struct Choices(Mutex<Offer>);

impl Choices {
    pub fn offer(&self, owner: &str, query: Find, mut targets: Vec<Target>) -> Vec<Target> {
        if targets.is_empty() {
            return targets;
        }
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.next += 1;
        let ticket = all.next;
        for target in &mut targets {
            target.ticket = ticket;
        }
        if all.pending.iter().filter(|(_, who, ..)| who == owner).count() >= 32
            && let Some(at) = all.pending.iter().position(|(_, who, ..)| who == owner)
        {
            all.pending.remove(at);
        }
        let candidates = targets.iter().cloned().map(|target| Candidate { target, gone: false }).collect();
        all.pending.push_back((ticket, owner.to_owned(), query, candidates));
        targets
    }

    pub fn take(&self, owner: &str, request: &Dispatch) -> Result<(Receipt, Kind), Failure> {
        let query = request.payload.query()?;
        let target = &request.target;
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let at = all.pending.iter().position(|(ticket, who, ..)| *ticket == target.ticket && who == owner)
            .ok_or_else(|| Failure::new(Failure::PEER_GONE, "expired choice"))?;
        let (_, _, offered, targets) = &all.pending[at];
        let chosen = targets.iter().find(|one| &one.target == target);
        let Some(chosen) = chosen.filter(|_| *offered == query) else {
            return Err(Failure::new(Failure::BAD_PARAMS, "the choice does not match"));
        };
        let gone = chosen.gone;
        all.pending.remove(at);
        if gone {
            return Err(Failure::new(Failure::PEER_GONE, "the target went away"));
        }
        Ok((Receipt { plugin: target.plugin.clone(), command: target.command.clone() }, query.kind))
    }

    pub fn forget(&self, plugin: &str) {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.pending.retain_mut(|(_, who, _, targets)| {
            for one in targets.iter_mut() {
                if one.target.plugin == plugin { one.gone = true; }
            }
            who != plugin && targets.iter().any(|one| !one.gone)
        });
    }
}

#[derive(Default)]
pub struct FakeIntents {
    choices: Choices,
    targets: Mutex<Vec<(Kind, Target)>>,
    sent: Mutex<Vec<Dispatch>>,
}

impl FakeIntents {
    pub fn set(&self, targets: Vec<(Kind, Target)>) {
        *self.targets.lock().unwrap_or_else(|e| e.into_inner()) = targets;
    }

    pub fn sent(&self) -> Vec<Dispatch> {
        self.sent.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Intents for FakeIntents {
    fn find(&self, caller: Caller, query: Find) -> BoxFuture<'_, Result<Vec<Target>, Failure>> {
        Box::pin(async move {
            query.check()?;
            let targets = self.targets.lock().unwrap_or_else(|e| e.into_inner());
            let matches = targets.iter().filter(|(kind, _)| *kind == query.kind);
            Ok(self.choices.offer(caller.plugin().unwrap_or_default(), query, matches.map(|(_, t)| t.clone()).collect()))
        })
    }

    fn dispatch(&self, caller: Caller, request: Dispatch) -> BoxFuture<'_, Result<Receipt, Failure>> {
        Box::pin(async move {
            let (receipt, wanted) = self.choices.take(caller.plugin().unwrap_or_default(), &request)?;
            let targets = self.targets.lock().unwrap_or_else(|e| e.into_inner());
            if !targets.iter().any(|(kind, t)| *kind == wanted && t.plugin == receipt.plugin && t.command == receipt.command) {
                return Err(Failure::new(Failure::PEER_GONE, "the target went away"));
            }
            self.sent.lock().unwrap_or_else(|e| e.into_inner()).push(request);
            Ok(receipt)
        })
    }
}
