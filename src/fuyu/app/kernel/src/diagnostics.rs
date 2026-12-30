use std::{
    fmt::Write,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use crate::{
    kernel::{Kernel, Plugin, Which},
    lock,
    redact::redacted,
    roster::Why,
    unit::Status,
};

const LONGEST: usize = 16 << 10;
const LINES: usize = 10;
const TAIL: u64 = 64 << 10;
const CUT: &str = "\n... (truncated)";

#[derive(Debug, Clone, Copy)]
pub struct About<'a> {
    pub version: &'a str,
    pub logs: &'a [&'a Path],
    pub touched: bool,
}

fn user_home() -> Option<String> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(name).ok()
}

fn troubled(plugin: &Plugin) -> bool {
    matches!(
        plugin.status,
        Status::Broken { .. }
            | Status::Waiting { .. }
            | Status::Off {
                why: Some(Why::Faults { .. })
            }
    )
}

fn told(plugin: &Plugin) -> String {
    let status = match &plugin.status {
        Status::Off { why: None } => "off".to_owned(),
        Status::Off { why: Some(why) } => format!("off: {why:?}"),
        other => format!("{other:?}"),
    };
    let slowed = if plugin.slowed { ", slowed" } else { "" };
    let official = if plugin.official { "" } else { ", third-party" };
    format!(
        "{} {} ({status}{slowed}{official})",
        plugin.id, plugin.version
    )
}

fn tail(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let whole = if start == 0 {
        0
    } else {
        let end = bytes.iter().position(|byte| *byte == b'\n');
        end.map_or(bytes.len(), |end| end + 1)
    };
    Ok(String::from_utf8_lossy(&bytes[whole..]).into_owned())
}

fn last_lines(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(LINES)..].to_vec()
}

fn cut(mut text: String) -> String {
    if text.len() > LONGEST {
        text.truncate(text.floor_char_boundary(LONGEST - CUT.len()));
        text.push_str(CUT);
    }
    text
}

struct Report {
    text: String,
    home: Option<String>,
}

impl Report {
    fn new(about: &About<'_>) -> Self {
        let text = format!(
            "- Fuyu {} on {}-{}\n",
            about.version,
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        Self {
            text,
            home: user_home(),
        }
    }

    fn clean(&self, line: &str) -> String {
        redacted(line, self.home.as_deref()).replace("```", "'''")
    }

    fn say(&mut self, line: &str) {
        let line = self.clean(line);
        let _ = writeln!(self.text, "- {line}");
    }

    fn add(&mut self, name: &str, lines: &[&str]) {
        if !lines.is_empty() {
            let lines: Vec<String> = lines.iter().map(|line| self.clean(line)).collect();
            let _ = write!(
                self.text,
                "\n### {name}\n```text\n{}\n```\n",
                lines.join("\n")
            );
        }
    }

    fn add_logs(&mut self, about: &About<'_>) {
        for path in about.logs {
            let text = tail(path).unwrap_or_default();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            self.add(&name, &last_lines(&text));
        }
    }

    fn done(self) -> String {
        cut(self.text)
    }
}

impl About<'_> {
    pub fn without_plugins(&self) -> String {
        let mut report = Report::new(self);
        report.say("the plugins are not running");
        report.add_logs(self);
        report.done()
    }
}

impl Kernel {
    pub async fn diagnostics(&self, about: About<'_>) -> String {
        let mut report = Report::new(&about);
        let started = *lock(&self.0.started);
        if started != Which::All {
            report.say(&format!("safe mode, started with {started:?}"));
        }
        if let Some(hunt) = self.hunt() {
            report.say(&format!("searching for a bad plugin, step {}", hunt.step));
        }
        let plugins = self.plugins();
        for plugin in &plugins {
            report.say(&told(plugin));
        }
        report.add_logs(&about);
        for plugin in plugins.iter().filter(|plugin| troubled(plugin)) {
            let log = self.log(&plugin.id).await;
            report.add(&plugin.id, &last_lines(&log));
        }
        if about.touched {
            for plugin in &plugins {
                let traces = self.traces(&plugin.id);
                let lines: Vec<String> = traces
                    .iter()
                    .map(|trace| format!("{:?} {} x{}", trace.did, trace.what, trace.times))
                    .collect();
                let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
                report.add(&format!("{} touched", plugin.id), &lines);
            }
        }
        report.done()
    }
}
