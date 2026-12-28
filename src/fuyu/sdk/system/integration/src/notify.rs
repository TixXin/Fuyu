//! `notify/v1`: notifications other programs show, and the counts on their icons in the Mac's Dock.
//!
//! Windows lets a program read the notifications of others only after the user allowed it. A Mac
//! has no way to read them, only the counts, and those need the Accessibility permission.

mod post;

pub use post::{Button, Post, Pressed, Quiet};

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "notify/v1";
/// The most rules one [`Wanted`] or [`Icons`] takes.
pub const MAX_RULES: usize = 256;
/// The longest text of a notification, in bytes; the rest is cut off.
pub const MAX_TEXT: usize = 4 * 1024;

/// Whether the user lets Fuyu read this.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Access {
    /// Yes.
    Allowed,
    /// No. Only the user can change that, in the settings of the system.
    Denied,
    /// The user was never asked.
    Undecided,
    /// This system has no such thing.
    #[default]
    Unsupported,
    #[serde(other)]
    Unknown,
}

/// What Fuyu may read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Allowed {
    /// The notifications of other programs; `unsupported` on a Mac.
    pub others: Access,
    /// The counts in the Dock; `unsupported` on Windows.
    pub badges: Access,
}

impl Allowed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Allowed { with_others => others: Access, with_badges => badges: Access });

/// A program that shows notifications.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Sender {
    /// Its id in the system, such as `com.squirrel.Discord.Discord`. Remember it by this.
    pub id: String,
    /// The name the system shows for it.
    pub name: String,
}

impl Sender {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Sender { with_id => id: String, with_name => name: String });

/// Which programs to hear. Upper and lower case do not matter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// This id.
    Id(String),
    /// Ids that start like this.
    IdStart(String),
    /// Ids with this in them.
    IdPart(String),
    /// This name.
    Name(String),
}

impl Rule {
    /// Whether it means this program. An empty rule means none.
    pub fn means(&self, sender: &Sender) -> bool {
        let (Self::Id(words) | Self::IdStart(words) | Self::IdPart(words) | Self::Name(words)) =
            self;
        if words.is_empty() {
            return false;
        }
        let words = words.to_lowercase();
        let id = sender.id.to_lowercase();
        match self {
            Self::Id(_) => id == words,
            Self::IdStart(_) => id.starts_with(&words),
            Self::IdPart(_) => id.contains(&words),
            Self::Name(_) => sender.name.to_lowercase() == words,
        }
    }
}

/// Hear these programs. The texts of any other are never read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Wanted {
    /// A program one of these means is heard; at most [`MAX_RULES`].
    pub from: Vec<Rule>,
}

impl Wanted {
    pub const fn new(from: Vec<Rule>) -> Self {
        Self { from }
    }
}

/// One notification of another program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Notice {
    /// The system's number of it. It is used again later, so tell two apart by `at_ms` as well.
    pub id: u32,
    /// Who shows it.
    pub sender: Sender,
    /// When it came, milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// Its lines, the title first; each at most [`MAX_TEXT`].
    pub texts: Vec<String>,
}

impl Notice {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Notice {
    with_id => id: u32,
    with_sender => sender: Sender,
    with_at_ms => at_ms: i64,
    with_texts => texts: Vec<String>,
});

/// What the notification centre holds of the programs you wanted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Notices {
    /// Whether they can be read. Anything but `allowed` comes with an empty list.
    pub access: Access,
    /// All that is there now, oldest first, not only what is new. One that is gone was read,
    /// dismissed or replaced.
    pub notices: Vec<Notice>,
}

impl Notices {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Notices { with_access => access: Access, with_notices => notices: Vec<Notice> });

/// Watch the icons of these programs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Icons {
    /// Bundle ids, at most [`MAX_RULES`].
    pub apps: Vec<String>,
}

impl Icons {
    pub const fn new(apps: Vec<String>) -> Self {
        Self { apps }
    }
}

/// The mark on one icon in the Dock.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Badge {
    /// The bundle id.
    pub app: String,
    /// The program runs.
    pub running: bool,
    /// What the mark says, usually a number; empty without one.
    pub text: String,
}

impl Badge {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Badge { with_app => app: String, with_running => running: bool, with_text => text: String });

/// The marks of the icons you watch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Badges {
    /// Whether they can be read. Anything but `allowed` comes with an empty list.
    pub access: Access,
    /// One for each program that is in the Dock.
    pub badges: Vec<Badge>,
}

impl Badges {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Badges { with_access => access: Access, with_badges => badges: Vec<Badge> });

service! {
    /// 收发系统通知。
    pub trait Notify as NotifyV1 = "notify/v1" {
        /// 发送或替换一条通知。只有用户操作触发的首次发送才可能弹系统授权框。
        ///
        /// 锁屏或读不到锁屏状态时照常送达，但拿掉按钮；系统设置不让锁屏显示内容时（Mac 一律
        /// 不让），再把标题换成插件名、正文换成浮屿自己的一句话，图片一并拿掉。确认解锁后原
        /// 内容静默换回。
        async fn show(Post) -> (), within 300;
        /// 替换自己发过的通知，不弹授权框。
        async fn update(Post) -> ();
        /// 撤销自己的通知，返回是否找到。
        async fn close(String) -> bool;
        /// 只查询，不会申请授权。
        async fn quiet_state(()) -> Quiet;
        /// 本插件的通知被点击。测试用这个信号模拟点击。
        ///
        /// 在 `start` 里订阅，插件休眠时点了照样送到并叫醒它。只送给发这条通知的那次安装：
        /// 插件换过包后，旧通知点了作废。锁着时只收点正文。浮屿退出前发的通知，重开后点了
        /// 收不到。
        event pressed -> Pressed;
        /// What the user allowed. It never asks.
        async fn access(()) -> Allowed;
        /// Have the system ask the user, and answer what is allowed after that. Call it only when
        /// the user pressed something for it: it fails with `unsupported` otherwise. The system
        /// asks once; after a no it answers `denied` at once.
        async fn ask(()) -> Allowed, within 300;
        /// Programs whose notifications were there lately, newest first, without their texts.
        async fn senders(()) -> Vec<Sender>;
        /// The notifications of these programs, sent again whenever they change. Windows is asked
        /// every two seconds while a plugin watches.
        state others(Wanted) -> Notices;
        /// The marks of these programs in the Dock, sent again whenever they change.
        state badges(Icons) -> Badges;
    }
}

#[derive(Default)]
struct Held {
    quiet: Quiet,
    locked: bool,
    posts: BTreeMap<(String, String), Post>,
    allowed: Allowed,
    answer: Option<Allowed>,
    asked: usize,
    senders: Vec<Sender>,
}

/// For plugin tests: it reads nothing and asks nobody. The states are given by the test.
#[derive(Default)]
pub struct FakeNotify(Mutex<Held>);

impl FakeNotify {
    /// What is allowed from here on.
    pub fn allow(&self, allowed: Allowed) {
        self.lock().allowed = allowed;
    }

    /// What the user answers when asked.
    pub fn will_answer(&self, allowed: Allowed) {
        self.lock().answer = Some(allowed);
    }

    /// How often the user was asked.
    pub fn asked(&self) -> usize {
        self.lock().asked
    }

    /// The programs seen lately.
    pub fn set_senders(&self, senders: Vec<Sender>) {
        self.lock().senders = senders;
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Notify for FakeNotify {
    fn show(&self, caller: Caller, post: Post) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.put(caller.plugin().unwrap_or(""), post, false) })
    }

    fn update(&self, caller: Caller, post: Post) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.put(caller.plugin().unwrap_or(""), post, true) })
    }

    fn close(&self, caller: Caller, id: String) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let key = (caller.plugin().unwrap_or("").to_owned(), id);
            Ok(self.lock().posts.remove(&key).is_some())
        })
    }

    fn quiet_state(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Quiet, Failure>> {
        Box::pin(async move { Ok(self.lock().quiet) })
    }

    fn access(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Allowed, Failure>> {
        Box::pin(async move { Ok(self.lock().allowed) })
    }

    fn ask(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Allowed, Failure>> {
        Box::pin(async move {
            let mut held = self.lock();
            held.asked += 1;
            if let Some(answer) = held.answer.take() {
                held.allowed = answer;
            }
            Ok(held.allowed)
        })
    }

    fn senders(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Vec<Sender>, Failure>> {
        Box::pin(async move { Ok(self.lock().senders.clone()) })
    }
}
