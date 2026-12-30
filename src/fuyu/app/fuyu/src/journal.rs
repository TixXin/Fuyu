use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    time::Duration,
};

use app_kernel::redact_sensitive;

const LONGEST: u64 = 1 << 20;
const FLUSH: Duration = Duration::from_millis(500);

enum Line {
    Text(String),
    Visibility(String),
    Flush(Sender<()>),
}

struct Journal(Sender<Line>);

fn dated(level: impl std::fmt::Display, text: impl std::fmt::Display) -> String {
    let text = redact_sensitive(&text.to_string());
    format!("{} {} {level} {text}\n", jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S%.3f"), std::process::id())
}

fn ours(target: &str) -> bool {
    ["fuyu", "app_"].iter().any(|head| target.starts_with(head))
}

fn place(file: &str, line: Option<u32>) -> String {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    format!(" [{name}:{}]", line.unwrap_or_default())
}

impl log::Log for Journal {
    fn enabled(&self, about: &log::Metadata<'_>) -> bool {
        about.level() <= if ours(about.target()) { log::Level::Info } else { log::Level::Warn }
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            let from = record.file().filter(|_| !ours(record.target())).map(|file| place(file, record.line())).unwrap_or_default();
            if record.target() == "app_island_visibility" {
                drop(self.0.send(Line::Visibility(dated(record.level(), record.args()))));
                return;
            }
            drop(self.0.send(Line::Text(dated(record.level(), format_args!("{}{from}", record.args())))));
        }
    }

    fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.0.send(Line::Flush(done)).is_ok() {
            _ = wait.recv_timeout(FLUSH);
        }
    }
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

fn open(path: &Path) -> io::Result<File> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::metadata(path).is_ok_and(|about| about.len() > LONGEST) {
        fs::rename(path, path.with_extension("old.log"))?;
    }
    append(path)
}

struct Writing {
    path: PathBuf,
    file: Option<File>,
    long: u64,
}

impl Writing {
    fn begin(path: &Path) -> io::Result<Self> {
        let file = open(path)?;
        let long = file.metadata()?.len();
        Ok(Self { path: path.to_owned(), file: Some(file), long })
    }

    fn add(&mut self, text: &str) {
        if self.long > LONGEST {
            self.file = None;
            self.file = open(&self.path).ok();
            self.long = 0;
        }
        if self.file.is_none() {
            self.file = append(&self.path).ok();
        }
        if let Some(file) = &mut self.file {
            drop(file.write_all(text.as_bytes()));
            self.long += text.len() as u64;
        }
    }
}

fn visibility(path: &Path, text: &str) -> io::Result<()> {
    const LIMIT: usize = 64 * 1024;
    use std::io::{Read, Seek, SeekFrom};
    let mut file = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path)?;
    let len = file.seek(SeekFrom::End(0))?;
    if len + text.len() as u64 > LIMIT as u64 {
        let start = len.saturating_sub((LIMIT / 2) as u64);
        file.seek(SeekFrom::Start(start))?;
        let mut tail = Vec::new();
        file.read_to_end(&mut tail)?;
        file.rewind()?;
        file.set_len(0)?;
        if let Some(end) = tail.iter().position(|byte| *byte == b'\n') {
            file.write_all(&tail[end + 1..])?;
        }
    }
    file.write_all(text.as_bytes())
}

pub fn start(path: &Path) -> io::Result<()> {
    let mut writing = Writing::begin(path)?;
    let visible = path.with_file_name("island-visibility.log");
    let (lines, inbox) = mpsc::channel();
    std::thread::Builder::new().name("journal".into()).spawn(move || {
        for line in inbox {
            match line {
                Line::Text(text) => writing.add(&text),
                Line::Visibility(text) => drop(visibility(&visible, &text)),
                Line::Flush(done) => drop(done.send(())),
            }
        }
    })?;
    log::set_boxed_logger(Box::new(Journal(lines))).map_err(io::Error::other)?;
    log::set_max_level(log::LevelFilter::Info);
    Ok(())
}

pub fn last_words(path: &Path, text: &str) {
    drop(open(path).and_then(|mut file| file.write_all(dated("CRASH", text).as_bytes())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_journal_is_put_aside_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("logs").join("fuyu.log");
        last_words(&path, "one");
        last_words(&path, "two");
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 2);
        fs::write(&path, vec![b'a'; LONGEST as usize + 1]).unwrap();
        last_words(&path, "three");
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1);
        assert!(folder.path().join("logs").join("fuyu.old.log").exists());
    }

    #[test]
    fn a_running_journal_is_put_aside_once_it_is_long() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fuyu.log");
        fs::write(&path, vec![b'a'; LONGEST as usize]).unwrap();
        let mut writing = Writing::begin(&path).unwrap();
        for line in ["one\n", "two\n", "three\n"] {
            writing.add(line);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "two\nthree\n");
        let aside = fs::metadata(folder.path().join("fuyu.old.log")).unwrap();
        assert_eq!(aside.len(), LONGEST + 4);
    }

    #[test]
    fn a_journal_that_cannot_be_put_aside_goes_on_in_the_same_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fuyu.log");
        fs::create_dir_all(folder.path().join("fuyu.old.log").join("taken")).unwrap();
        let mut writing = Writing::begin(&path).unwrap();
        writing.add(&"a".repeat(LONGEST as usize + 1));
        writing.add("two\n");
        writing.add("three\n");
        assert!(fs::read_to_string(&path).unwrap().ends_with("atwo\nthree\n"));
    }

    #[test]
    fn nothing_secret_is_written_down() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fuyu.log");
        last_words(
            &path,
            "Authorization: Bearer Marked1\nhttp://me:Marked2@proxy.example:1 for marked@example.com",
        );
        let (lines, inbox) = mpsc::channel();
        let said = format_args!("token=Marked3 in C:\\Users\\me\\.fuyu").to_string();
        log::Log::log(
            &Journal(lines),
            &log::Record::builder()
                .target("fuyu")
                .args(format_args!("{said}"))
                .build(),
        );
        let Line::Text(line) = inbox.recv().unwrap() else {
            panic!()
        };
        let written = fs::read_to_string(&path).unwrap() + &line;
        assert!(!written.to_lowercase().contains("marked"), "{written}");
        assert!(
            written.contains("proxy.example:1") && written.contains("Users\\me"),
            "{written}"
        );
        assert_eq!(written.lines().count(), 3);
    }

    #[test]
    fn a_line_of_others_says_where_it_is_from() {
        assert_eq!(place("crates\\gpui\\src/window.rs", Some(7)), " [window.rs:7]");
        assert_eq!(place("", None), " [:0]");
    }

    #[test]
    fn others_are_heard_only_when_something_is_wrong() {
        let journal = Journal(mpsc::channel().0);
        let hears = |target: &str, level| log::Log::enabled(&journal, &log::Metadata::builder().target(target).level(level).build());
        assert!(hears("fuyu::app", log::Level::Info));
        assert!(!hears("gpui::window", log::Level::Info));
        assert!(hears("gpui::window", log::Level::Warn));
    }
}
