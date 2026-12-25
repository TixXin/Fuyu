//! `clipboard/v1`: the system clipboard. The history of what was copied is a plugin's business.
//!
//! Content that a password manager marked as not to be recorded is only announced: its [`Change`]
//! has a number, a time and [`Change::private`]. It is never kept, saved or sent again, and
//! `read` gives it only when [`Read::include_private`] asks for it.
//!
//! The kept changes are there for a main program that crashed. It deletes them when it quits.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "clipboard/v1";

/// Text in a [`Change`] longer than this many bytes is handed over as a blob.
pub const INLINE_LIMIT: usize = 64 * 1024;
/// The most bytes one field of [`Write`] can carry.
pub const MAX_FIELD_BYTES: usize = 64 << 20;
/// How long a change is kept for subscribers that come late, in milliseconds.
pub const KEEP_MS: i64 = 600_000;
/// The most changes kept.
pub const KEEP_CHANGES: usize = 64;
/// The most bytes kept.
pub const KEEP_BYTES: usize = 64 << 20;
/// How long a [`Borrow`] lasts when it does not say.
pub const LOAN_MS: u32 = 5_000;
/// The longest a [`Borrow`] can last.
pub const MAX_LOAN_MS: u32 = BUDGET_MS;
/// How long one plugin can hold the clipboard within [`BUDGET_WINDOW_MS`]. A [`Borrow`] beyond
/// that fails with `busy`.
pub const BUDGET_MS: u32 = 10_000;
/// The span [`BUDGET_MS`] is counted over.
pub const BUDGET_WINDOW_MS: u32 = 60_000;
/// Every loan counts at least this long against [`BUDGET_MS`].
pub const LOAN_COST_MS: u32 = 250;
/// [`Change::written_by`] when the main program wrote for itself.
pub const MAIN_PROGRAM: &str = "fuyu";

/// A sort of content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Plain text.
    Text,
    /// HTML.
    Html,
    /// A picture, always handed over as PNG.
    Image,
    /// Files and folders.
    Files,
}

/// Where the bytes of one piece of content are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Data {
    /// Right here: the text itself, or Base64 for a picture.
    Inline(String),
    /// A blob of the main program.
    Blob(u64),
    /// A file to read. Only in [`Write`].
    Path(String),
}

/// What is, or should be, on the clipboard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Content {
    /// Plain text.
    pub text: Option<Data>,
    /// An HTML fragment.
    pub html: Option<Data>,
    /// A PNG picture.
    pub image: Option<Data>,
    /// Absolute paths with forward slashes.
    pub files: Vec<String>,
}

impl Content {
    /// Only plain text.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(Data::Inline(text.into())),
            ..Self::default()
        }
    }

    /// The sorts that are filled in.
    pub fn kinds(&self) -> Vec<Kind> {
        let filled = [
            (Kind::Text, self.text.is_some()),
            (Kind::Html, self.html.is_some()),
            (Kind::Image, self.image.is_some()),
            (Kind::Files, !self.files.is_empty()),
        ];
        filled
            .into_iter()
            .filter_map(|(kind, is_there)| is_there.then_some(kind))
            .collect()
    }
}

/// The program content came from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Program {
    /// The file name of the program, or its bundle id on Mac.
    pub name: String,
    /// The whole path, with forward slashes. Empty when the system does not say.
    pub path: String,
    /// The system did not name an owner, so this is the program that was in front.
    pub guessed: bool,
}

/// Read the clipboard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Read {
    /// Which sorts to read; empty means all of them.
    pub kinds: Vec<Kind>,
    /// Also give content marked as not to be recorded. Each such read is logged.
    pub include_private: bool,
    /// Read the kept change with this [`Change::seq`] instead of what is there now. Fails with
    /// `not-found` once it is no longer kept; changes marked as not to be recorded never are.
    pub seq: Option<u64>,
}

/// What is on the clipboard now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Current {
    /// The sorts present, whether or not they were read.
    pub kinds: Vec<Kind>,
    /// Marked as not to be recorded. `content` is empty unless [`Read::include_private`] asked
    /// for it; do not store or send it.
    pub private: bool,
    /// It was copied on another device (macOS Universal Clipboard); `program` is then empty.
    pub remote: bool,
    /// The plugin the main program wrote this for, or [`MAIN_PROGRAM`].
    pub written_by: Option<String>,
    /// The program it came from.
    pub program: Option<Program>,
    /// The content.
    #[serde(flatten)]
    pub content: Content,
}

/// Put content on the clipboard, replacing what is there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Write {
    /// At least one field must be filled in. HTML needs text beside it.
    #[serde(flatten)]
    pub content: Content,
    /// Mark it so that no clipboard history records it and no cloud clipboard takes it.
    pub unrecorded: bool,
}

/// What sorts of content are there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Formats {
    /// The sorts Fuyu knows.
    pub kinds: Vec<Kind>,
    /// Every format name of the system.
    pub names: Vec<String>,
    /// Marked as not to be recorded.
    pub private: bool,
}

/// Who put the content there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Owner {
    /// The plugin the main program wrote this for, or [`MAIN_PROGRAM`].
    pub written_by: Option<String>,
    /// The program it came from.
    pub program: Option<Program>,
}

/// Set the clipboard aside, use it, and have it put back. No change made meanwhile is announced.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Borrow {
    /// It is put back after this long even without [`GiveBack`]; `None` means [`LOAN_MS`]. It is
    /// cut to what is left of [`BUDGET_MS`], and [`Borrowed::limit_ms`] says what was given.
    pub limit_ms: Option<u32>,
}

/// The clipboard is yours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Borrowed {
    /// The handle for [`GiveBack`].
    pub loan: u64,
    /// It is put back after this long.
    pub limit_ms: u32,
}

/// Put back what was there before the [`Borrow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GiveBack {
    /// From [`Borrowed`].
    pub loan: u64,
}

/// Which changes to hear about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Watch {
    /// The [`Change::seq`] you received last. Kept changes after it are sent first. `0` asks for
    /// all that are kept, `None` for new ones only.
    pub after: Option<u64>,
}

/// The clipboard changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Change {
    /// Rises with every change, also across restarts. Not every number reaches you.
    pub seq: u64,
    /// Milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// Marked as not to be recorded. Nothing but `seq`, `at_ms` and this is set.
    pub private: bool,
    /// It was copied on another device (macOS Universal Clipboard); `program` is then empty.
    pub remote: bool,
    /// The plugin the main program wrote this for, or [`MAIN_PROGRAM`].
    pub written_by: Option<String>,
    /// The program it came from.
    pub program: Option<Program>,
    /// The sorts present. Empty when the clipboard was cleared.
    pub kinds: Vec<Kind>,
    /// Sorts that belong in `content` but were left out because your blobs are full. Release
    /// some, then ask again with [`Read::seq`].
    pub missing: Vec<Kind>,
    /// Text and HTML longer than [`INLINE_LIMIT`] and every picture are blobs that you release.
    /// A picture is left out when there is text. When there are files everything else is left
    /// out, except the picture that came along with a single file.
    #[serde(flatten)]
    pub content: Content,
}

service! {
    /// The system clipboard.
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        /// Read what is there.
        async fn read(Read) -> Current;
        /// Replace what is there.
        async fn write(Write) -> ();
        /// Which sorts are there.
        async fn formats(()) -> Formats;
        /// Who put it there.
        async fn owner(()) -> Owner;
        /// Set the content aside.
        async fn borrow(Borrow) -> Borrowed;
        /// Put it back.
        async fn give_back(GiveBack) -> ();
        /// Every change.
        event watch(Watch) -> Change;
    }
}

#[derive(Default)]
struct Board {
    content: Content,
    private: bool,
    written_by: Option<String>,
    loans: u64,
    loan: Option<(u64, Content, bool, Option<String>)>,
}

/// A clipboard for plugin tests: it lives in memory and never touches the real one.
#[derive(Default)]
pub struct FakeClipboard {
    board: Mutex<Board>,
}

impl FakeClipboard {
    /// What another program copied.
    pub fn copy(&self, content: Content, private: bool) {
        let mut board = self.lock();
        board.content = content;
        board.private = private;
        board.written_by = None;
    }

    /// What is there now.
    pub fn content(&self) -> Content {
        self.lock().content.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Clipboard for FakeClipboard {
    fn read(&self, _caller: Caller, request: Read) -> BoxFuture<'_, Result<Current, Failure>> {
        if request.seq.is_some() {
            return done(Err(Failure::new("not-found", "the fake keeps no changes")));
        }
        let board = self.lock();
        let wants = |kind| request.kinds.is_empty() || request.kinds.contains(&kind);
        let is_withheld = board.private && !request.include_private;
        let held = if is_withheld {
            Content::default()
        } else {
            board.content.clone()
        };
        let content = Content {
            text: held.text.filter(|_| wants(Kind::Text)),
            html: held.html.filter(|_| wants(Kind::Html)),
            image: held.image.filter(|_| wants(Kind::Image)),
            files: if wants(Kind::Files) {
                held.files
            } else {
                Vec::new()
            },
        };
        done(Ok(Current {
            kinds: board.content.kinds(),
            private: board.private,
            remote: false,
            written_by: board.written_by.clone(),
            program: None,
            content,
        }))
    }

    fn write(&self, caller: Caller, request: Write) -> BoxFuture<'_, Result<(), Failure>> {
        let kinds = request.content.kinds();
        if kinds.is_empty() || (request.content.html.is_some() && request.content.text.is_none()) {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "nothing to write")));
        }
        let mut board = self.lock();
        board.content = request.content;
        board.private = request.unrecorded;
        board.written_by = Some(caller.plugin().unwrap_or(MAIN_PROGRAM).to_owned());
        done(Ok(()))
    }

    fn formats(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Formats, Failure>> {
        let board = self.lock();
        done(Ok(Formats {
            kinds: board.content.kinds(),
            names: Vec::new(),
            private: board.private,
        }))
    }

    fn owner(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Owner, Failure>> {
        done(Ok(Owner {
            written_by: self.lock().written_by.clone(),
            program: None,
        }))
    }

    fn borrow(&self, _caller: Caller, request: Borrow) -> BoxFuture<'_, Result<Borrowed, Failure>> {
        let mut board = self.lock();
        if board.loan.is_some() {
            return done(Err(Failure::new("busy", "it is already borrowed")));
        }
        board.loans += 1;
        let loan = board.loans;
        board.loan = Some((
            loan,
            board.content.clone(),
            board.private,
            board.written_by.clone(),
        ));
        let limit_ms = request.limit_ms.unwrap_or(LOAN_MS).clamp(1, MAX_LOAN_MS);
        done(Ok(Borrowed { loan, limit_ms }))
    }

    fn give_back(&self, _caller: Caller, request: GiveBack) -> BoxFuture<'_, Result<(), Failure>> {
        let mut board = self.lock();
        let Some((_, content, private, written_by)) =
            board.loan.take_if(|held| held.0 == request.loan)
        else {
            return done(Err(Failure::new(Failure::NOT_FOUND, "no such loan")));
        };
        board.content = content;
        board.private = private;
        board.written_by = written_by;
        done(Ok(()))
    }
}
