use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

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
        self.invalidate(|owner, _, target| owner == plugin || target.plugin == plugin);
    }

    fn invalidate(&self, gone: impl Fn(&str, Kind, &Target) -> bool) {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.pending.retain_mut(|(_, owner, query, candidates)| {
            for one in candidates.iter_mut() {
                if gone(owner, query.kind, &one.target) {
                    one.gone = true;
                }
            }
            candidates.iter().any(|one| !one.gone)
        });
    }
}

#[derive(Default)]
struct Simulation {
    choices: Choices,
    targets: Vec<(Kind, Target)>,
    disabled: HashSet<String>,
    sent: Vec<Dispatch>,
}

fn declaration(kind: Kind, target: &Target) -> (&str, &str, &str) {
    (&target.plugin, &target.command, kind.name())
}

fn in_path(caller: &Caller, plugin: &str) -> bool {
    caller.path.iter().any(|id| id.as_ref() == plugin)
}

/// 在内存里模拟选择和投递。不会启动插件、打开窗口或读取文件。
/// 直接调用时用 `Caller::of` 指定发送者。通过 `fuyu_plugin::fake::Fake` 调用时，发送者是 `test-plugin`。
///
/// ```
/// use fuyu_api::{Caller, Failure};
/// use fuyu_contracts_plugins::intents::{Dispatch, FakeIntents, Find, Intents, Kind, Payload, Target};
///
/// # async fn example() -> Result<(), Failure> {
/// let fake = FakeIntents::default();
/// let sender = Caller::of(&"sidebar".into());
/// fake.set(vec![(Kind::Files, Target {
///     plugin: "reader".into(), command: "open".into(), title: "打开".into(), ticket: 0,
/// })]);
/// let query = Find { kind: Kind::Files, count: 1 };
/// let target = fake.find(sender.clone(), query).await?.remove(0);
/// fake.reinstall("reader");
/// let payload = Payload::Files(vec!["a.txt".into()]);
/// let error = fake.dispatch(sender, Dispatch { target, payload }).await.unwrap_err();
/// assert!(error.is(Failure::PEER_GONE));
/// assert!(fake.sent().is_empty());
/// # Ok(())
/// # }
/// # let mut call = std::pin::pin!(example());
/// # let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
/// # assert_eq!(call.as_mut().poll(&mut cx), std::task::Poll::Ready(Ok(())));
/// ```
#[derive(Default)]
pub struct FakeIntents(Mutex<Simulation>);

impl FakeIntents {
    fn lock(&self) -> MutexGuard<'_, Simulation> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 给出完整的接收列表。票号填 0，投递时用 `find` 返回的原项。
    /// 按插件 ID、命令 ID 和种类认目标。撤掉再加回来也要重选。改标题和排序不影响旧选择。
    /// 只撤接收命令不影响该插件发起的查询。整包替换另调 [`Self::reinstall`]。
    /// 休眠唤醒或试装失败后恢复原对象时，保留原列表即可。
    pub fn set(&self, targets: Vec<(Kind, Target)>) {
        let current: HashSet<_> = targets.iter().map(|(kind, t)| declaration(*kind, t)).collect();
        let mut state = self.lock();
        state.choices.invalidate(|_, kind, t| !current.contains(&declaration(kind, t)));
        state.targets = targets;
    }

    /// 同版重装、换运行时或主动回退成功时调用。这个插件发起的旧查询和指向它的旧选择都失效。
    /// 列表和启用状态不变。发送者没有接收命令也能用它的插件 ID。
    pub fn reinstall(&self, plugin: &str) {
        self.lock().choices.forget(plugin);
    }

    /// 默认启用。停用后，其他人查不到它，它自己查会收到 `peer-gone`。重新启用后双方都要重选。
    pub fn set_enabled(&self, plugin: &str, enabled: bool) {
        let mut state = self.lock();
        if enabled {
            state.disabled.remove(plugin);
        } else if state.disabled.insert(plugin.to_owned()) {
            state.choices.forget(plugin);
        }
    }

    /// 只记成功的模拟投递，按投递顺序返回。
    pub fn sent(&self) -> Vec<Dispatch> {
        self.lock().sent.clone()
    }
}

impl Intents for FakeIntents {
    fn find(&self, caller: Caller, query: Find) -> BoxFuture<'_, Result<Vec<Target>, Failure>> {
        Box::pin(async move {
            query.check()?;
            let state = self.lock();
            let owner = caller.plugin().unwrap_or_default();
            if state.disabled.contains(owner) {
                return Err(Failure::new(Failure::PEER_GONE, "the sender is disabled"));
            }
            let matches = state.targets.iter()
                .filter(|(kind, t)| {
                    *kind == query.kind && !state.disabled.contains(&t.plugin) && !in_path(&caller, &t.plugin)
                })
                .map(|(_, t)| t.clone())
                .collect();
            Ok(state.choices.offer(owner, query, matches))
        })
    }

    fn dispatch(&self, caller: Caller, request: Dispatch) -> BoxFuture<'_, Result<Receipt, Failure>> {
        Box::pin(async move {
            let mut state = self.lock();
            let (receipt, kind) = state.choices.take(caller.plugin().unwrap_or_default(), &request)?;
            if in_path(&caller, &receipt.plugin) {
                return Err(Failure::new(Failure::BAD_PARAMS, "circular command"));
            }
            let chosen = declaration(kind, &request.target);
            if state.disabled.contains(&receipt.plugin)
                || !state.targets.iter().any(|(kind, t)| declaration(*kind, t) == chosen)
            {
                return Err(Failure::new(Failure::PEER_GONE, "the target went away"));
            }
            state.sent.push(request);
            Ok(receipt)
        })
    }
}
