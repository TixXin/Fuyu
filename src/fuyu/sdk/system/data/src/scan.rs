//! `scan/v1`: go through files in the main program and hand a plugin only what it asked for.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, Out, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "scan/v1";

/// The longest line that comes as text; a longer one is kept as a blob.
pub const MAX_LINE: usize = 64 * 1024;
/// How much of a longer line comes along as its start.
pub const HEAD_OF_LONG: usize = 4 * 1024;
/// The most files one plugin can follow at once.
pub const MAX_TAILS: usize = 32;
/// The most of [`Tail::back`].
pub const MAX_BACK: u64 = 4 * 1024 * 1024;
/// The most entries [`Scan::tree`] looks at before it stops.
pub const MAX_VISITED: usize = 200_000;
/// The most patterns in [`Tree::include`] and [`Tree::exclude`] together.
pub const MAX_PATTERNS: usize = 32;
/// The most files of one [`Lines`].
pub const MAX_FILES: usize = 1_000;
/// [`Lines::head_bytes`] when it is 0.
pub const HEAD_BYTES: u64 = 64 * 1024;
/// The most of [`Lines::head_bytes`].
pub const MAX_HEAD_BYTES: u64 = 4 * 1024 * 1024;
/// The most matches of one file.
pub const MAX_PER_FILE: u32 = 1_000;

/// One line, without its line end. Bytes that are not UTF-8 are replaced.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Line {
    /// The line, or its first [`HEAD_OF_LONG`] bytes when it is longer than [`MAX_LINE`].
    pub text: String,
    /// The whole of a long line, as a blob of yours. Release it when you are done. Absent when the
    /// line is short, or when there was no room for it.
    pub blob: Option<u64>,
    /// How long the line is, in bytes.
    pub bytes: u64,
}

impl Line {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Line { with_text => text: String, with_blob => blob: Option<u64>, with_bytes => bytes: u64 });

/// Follow the end of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Tail {
    /// Relative to the plugin's data folder, or absolute. It must exist.
    pub path: String,
    /// Also give the whole lines of the last this many bytes, at most [`MAX_BACK`].
    pub back: u64,
}

impl Tail {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Tail { with_path => path: String, with_back => back: u64 });

/// Why [`Grown`] starts again at the beginning of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Restart {
    /// The file got shorter.
    Truncated,
    /// Another file is at this path now.
    Replaced,
    #[serde(other)]
    Unknown,
}

/// Lines that were added to a followed file. Only whole lines come: what is after the last line
/// end waits for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Grown {
    /// As in [`Tail::path`].
    pub path: String,
    /// In order.
    pub lines: Vec<Line>,
    /// The byte after the last of these lines.
    pub offset: u64,
    /// Forget what came before: these lines are from the beginning of the file.
    pub restarted: Option<Restart>,
    /// The file is not there. It is still followed; it restarts when it is back.
    pub gone: bool,
}

impl Grown {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Grown {
    with_path => path: String,
    with_lines => lines: Vec<Line>,
    with_offset => offset: u64,
    with_restarted => restarted: Option<Restart>,
    with_gone => gone: bool,
});

/// List what is below a folder. Links are listed and not followed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Tree {
    /// The folder.
    pub path: String,
    /// Keep only what one of these matches; all when empty. `*` and `?` stay inside one name,
    /// `**` crosses folders. A pattern without `/` is matched against the name alone, any other
    /// against the path below the folder.
    pub include: Vec<String>,
    /// Leave these out, and do not look inside an excluded folder.
    pub exclude: Vec<String>,
    /// Keep only what changed at or after this time; 0 keeps all.
    pub modified_since_ms: u64,
    /// How many folders deep to look; 0 means no limit, 1 only the folder itself.
    pub max_depth: u32,
    /// List folders too, not only files and links.
    pub folders: bool,
}

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Tree {
    with_path => path: String,
    with_include => include: Vec<String>,
    with_exclude => exclude: Vec<String>,
    with_modified_since_ms => modified_since_ms: u64,
    with_max_depth => max_depth: u32,
    with_folders => folders: bool,
});

/// One entry of a tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Branch {
    /// The path below [`Tree::path`], with forward slashes.
    pub path: String,
    /// It is a folder.
    pub dir: bool,
    /// It is a link.
    pub link: bool,
    /// Bytes of a file.
    pub size: u64,
    /// When it last changed.
    pub modified_ms: u64,
}

impl Branch {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Branch {
    with_path => path: String,
    with_dir => dir: bool,
    with_link => link: bool,
    with_size => size: u64,
    with_modified_ms => modified_ms: u64,
});

/// Some of the entries of a tree. There is always at least one page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct TreePage {
    /// Folder by folder, by name inside one.
    pub entries: Vec<Branch>,
    /// Folders below that could not be read.
    pub unreadable: Vec<String>,
    /// On the last page: [`MAX_VISITED`] was reached and the rest was not looked at.
    pub truncated: bool,
}

impl TreePage {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(TreePage {
    with_entries => entries: Vec<Branch>,
    with_unreadable => unreadable: Vec<String>,
    with_truncated => truncated: bool,
});

/// What a line must hold to be given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Rule {
    /// All of these, as they are written.
    pub contains: Vec<String>,
    /// Look only at this many bytes at the start of the line; 0 looks at the whole line, up to
    /// its first mebibyte.
    pub within: u32,
}

impl Rule {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Rule { with_contains => contains: Vec<String>, with_within => within: u32 });

/// Find lines near the beginning of files, such as a title.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Lines {
    /// At most [`MAX_FILES`].
    pub files: Vec<String>,
    /// A line is given for the first rule it fits; every line when there is none.
    pub rules: Vec<Rule>,
    /// Look at the lines that start in this many bytes; 0 means [`HEAD_BYTES`].
    pub head_bytes: u64,
    /// Stop a file after this many matches; 0 means [`MAX_PER_FILE`].
    pub per_file: u32,
}

impl Lines {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Lines {
    with_files => files: Vec<String>,
    with_rules => rules: Vec<Rule>,
    with_head_bytes => head_bytes: u64,
    with_per_file => per_file: u32,
});

/// A line that fitted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Found {
    /// Which of [`Lines::files`], from 0.
    pub file: u32,
    /// Which of [`Lines::rules`], from 0.
    pub rule: u32,
    /// The line number, from 1.
    pub number: u64,
    /// Where the line starts, in bytes.
    pub offset: u64,
    /// The line.
    pub line: Line,
}

impl Found {
    pub const fn new(file: u32, rule: u32, number: u64, offset: u64, line: Line) -> Self {
        Self { file, rule, number, offset, line }
    }
}

/// A file that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Unread {
    /// Which of [`Lines::files`], from 0.
    pub file: u32,
    /// An error code such as `not-found`.
    pub code: String,
    /// What happened.
    pub message: String,
}

impl Unread {
    pub const fn new(file: u32, code: String, message: String) -> Self {
        Self { file, code, message }
    }
}

/// Some of the matches. There is always at least one page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct LinesPage {
    /// File by file, in order.
    pub found: Vec<Found>,
    /// Files that gave nothing because they could not be read.
    pub unread: Vec<Unread>,
}

impl LinesPage {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(LinesPage { with_found => found: Vec<Found>, with_unread => unread: Vec<Unread> });

/// Go through whole files from where an earlier call stopped. There is no
/// [`MAX_HEAD_BYTES`] here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct StreamLines {
    /// Files to go through, at most [`MAX_FILES`], in this order. Relative to the plugin's data
    /// folder, or absolute.
    pub files: Vec<String>,
    /// A line is given for the first rule it fits; every line when there is none. A rule looks at
    /// the first MiB of a line.
    pub rules: Vec<Rule>,
    /// Where to start in a file, by its path as written in [`StreamLines::files`]; a file that is
    /// not here starts at 0. A file that is now shorter than this starts at 0 again. A file that
    /// was replaced by a longer one is not noticed.
    pub offsets: BTreeMap<String, u64>,
    /// Stop a file after this many matches; 0 means no limit. The next call goes on after them.
    pub per_file: u32,
    /// Unpack files that are compressed with Zstandard, by their `.zst` name or their first bytes.
    /// The other files are read as they are. Offsets in a compressed file count unpacked bytes.
    pub zstd: bool,
    /// Also give a last line that has no line end. Leave it off for a file that is still written
    /// to: the line then waits, and comes whole in a later call.
    pub unfinished: bool,
}

impl StreamLines {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(StreamLines {
    with_files => files: Vec<String>,
    with_rules => rules: Vec<Rule>,
    with_offsets => offsets: BTreeMap<String, u64>,
    with_per_file => per_file: u32,
    with_zstd => zstd: bool,
    with_unfinished => unfinished: bool,
});

/// Some of the matches of [`Scan::stream_lines`]. There is always at least one page, and only the
/// last one says where to go on: when the call fails or is dropped, drop what it gave.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct StreamLinesPage {
    /// File by file, in order. [`Found::number`] counts from 1 at where this call started.
    pub found: Vec<Found>,
    /// Files that could not be read, or not to the end.
    pub unread: Vec<Unread>,
    /// On the last page: where each file of the request stands now, to pass as
    /// [`StreamLines::offsets`] next time.
    pub offsets: BTreeMap<String, u64>,
    /// On the last page: the files, by their place in [`StreamLines::files`], that started at 0
    /// again because they got shorter. Forget what you had from them.
    pub restarted: Vec<u32>,
    /// On the last page: the time ran out. Call again with the offsets to go on.
    pub more: bool,
}

impl StreamLinesPage {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(StreamLinesPage {
    with_found => found: Vec<Found>,
    with_unread => unread: Vec<Unread>,
    with_offsets => offsets: BTreeMap<String, u64>,
    with_restarted => restarted: Vec<u32>,
    with_more => more: bool,
});

service! {
    /// Go through files without loading them into the plugin.
    pub trait Scan as ScanV1 = "scan/v1" {
        /// List what is below a folder. Dropping the call stops it.
        stream fn tree(Tree) -> TreePage;
        /// Find lines near the beginning of files. Dropping the call stops it.
        stream fn lines(Lines) -> LinesPage;
        /// Find lines in whole files, from where an earlier call stopped. Dropping the call stops
        /// it.
        stream fn stream_lines(StreamLines) -> StreamLinesPage, within 300;
        /// Lines added to a file.
        event tail(Tail) -> Grown;
    }
}

/// Scanning for plugin tests: it records what was asked and answers with the pages queued by
/// [`FakeScan::answer_tree`], [`FakeScan::answer_lines`] and [`FakeScan::answer_stream_lines`].
#[derive(Default)]
pub struct FakeScan {
    trees: Mutex<Vec<Tree>>,
    lines: Mutex<Vec<Lines>>,
    stream_lines: Mutex<Vec<StreamLines>>,
    tree_pages: Mutex<VecDeque<TreePage>>,
    line_pages: Mutex<VecDeque<LinesPage>>,
    stream_line_pages: Mutex<VecDeque<Vec<StreamLinesPage>>>,
}

impl FakeScan {
    /// Queue the answer of the next tree.
    pub fn answer_tree(&self, page: TreePage) {
        self.tree_pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(page);
    }

    /// Queue the answer of the next search for lines.
    pub fn answer_lines(&self, page: LinesPage) {
        self.line_pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(page);
    }

    /// Queue a single-page answer for the next [`Scan::stream_lines`] call.
    pub fn answer_stream_lines(&self, page: StreamLinesPage) {
        self.answer_stream_lines_pages(vec![page]);
    }

    /// Queue a multi-page answer for the next [`Scan::stream_lines`] call.
    pub fn answer_stream_lines_pages(&self, pages: Vec<StreamLinesPage>) {
        let pages = if pages.is_empty() {
            vec![StreamLinesPage::default()]
        } else {
            pages
        };
        self.stream_line_pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(pages);
    }

    /// Every tree asked for so far.
    pub fn asked_trees(&self) -> Vec<Tree> {
        self.trees
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Every search for lines so far.
    pub fn asked_lines(&self) -> Vec<Lines> {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Every [`Scan::stream_lines`] request asked for so far.
    pub fn asked_stream_lines(&self) -> Vec<StreamLines> {
        self.stream_lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Scan for FakeScan {
    fn tree(
        &self,
        _caller: Caller,
        request: Tree,
        out: Out<TreePage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            self.trees
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let page = self
                .tree_pages
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            out.send(&page.unwrap_or_default())
        })
    }

    fn lines(
        &self,
        _caller: Caller,
        request: Lines,
        out: Out<LinesPage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            self.lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let page = self
                .line_pages
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            out.send(&page.unwrap_or_default())
        })
    }

    fn stream_lines(
        &self,
        _caller: Caller,
        request: StreamLines,
        out: Out<StreamLinesPage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            if request.files.len() > MAX_FILES {
                return Err(Failure::new(
                    Failure::BAD_PARAMS,
                    format!("one search takes at most {MAX_FILES} files"),
                ));
            }
            self.stream_lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let pages = self
                .stream_line_pages
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .unwrap_or_else(|| vec![StreamLinesPage::default()]);
            for page in pages {
                out.send(&page)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use fuyu_api::Parts;

    use super::*;

    fn now<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the fake answers at once"),
        }
    }

    #[test]
    fn stream_lines_wire_format_and_fake_queue_round_trip() {
        let mut offsets = BTreeMap::new();
        offsets.insert("a.jsonl".to_owned(), 128);
        let request = StreamLines::new()
            .with_files(vec!["a.jsonl".into()])
            .with_offsets(offsets.clone())
            .with_per_file(50)
            .with_zstd(true)
            .with_unfinished(true);
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["perFile"], 50);
        assert_eq!(json["zstd"], true);
        assert_eq!(json["unfinished"], true);
        assert_eq!(json["offsets"]["a.jsonl"], 128);
        assert_eq!(
            serde_json::from_value::<StreamLines>(json).unwrap(),
            request
        );

        let fake = FakeScan::default();
        let first = StreamLinesPage::new().with_found(vec![Found::new(
            0,
            0,
            1,
            128,
            Line::new().with_text("ok".into()).with_bytes(2),
        )]);
        let second = StreamLinesPage::new()
            .with_offsets(offsets)
            .with_restarted(vec![0]);
        fake.answer_stream_lines_pages(vec![first.clone(), second.clone()]);

        let received: Arc<Mutex<Vec<StreamLinesPage>>> = Arc::default();
        let sink = Arc::clone(&received);
        let out = Out::new(Parts::new(Arc::new(move |body: Vec<u8>| {
            sink.lock()
                .unwrap()
                .push(serde_json::from_slice(&body).unwrap());
        })));
        now(fake.stream_lines(Caller::default(), request.clone(), out)).unwrap();
        assert_eq!(fake.asked_stream_lines(), vec![request]);
        assert_eq!(*received.lock().unwrap(), vec![first, second]);
    }
}
