use std::{fmt::Write, path::Path};

use crate::{
    kernel::{Kernel, Plugin},
    redact::redacted,
    roster::Why,
    unit::Status,
};

const LONGEST: usize = 16 << 10;
const LINES: usize = 10;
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

impl Kernel {
    pub async fn diagnostics(&self, about: About<'_>) -> String {
        let home = user_home();
        let clean = |line: &str| redacted(line, home.as_deref()).replace("```", "'''");
        let mut text = format!(
            "- Fuyu {} on {}-{}\n",
            about.version,
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        if let Some(hunt) = self.hunt() {
            let _ = writeln!(text, "- searching for a bad plugin, step {}", hunt.step);
        }
        let plugins = self.plugins();
        for plugin in &plugins {
            let _ = writeln!(text, "- {}", clean(&told(plugin)));
        }
        let mut add = |name: &str, lines: &[String]| {
            if !lines.is_empty() {
                let lines: Vec<String> = lines.iter().map(|line| clean(line)).collect();
                let _ = write!(text, "\n### {name}\n```text\n{}\n```\n", lines.join("\n"));
            }
        };
        let owned = |text: &str| -> Vec<String> {
            last_lines(text).into_iter().map(str::to_owned).collect()
        };
        for path in about.logs {
            let bytes = std::fs::read(path).unwrap_or_default();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            add(&name, &owned(&String::from_utf8_lossy(&bytes)));
        }
        for plugin in plugins.iter().filter(|plugin| troubled(plugin)) {
            add(&plugin.id, &owned(&self.log(&plugin.id).await));
        }
        if about.touched {
            for plugin in &plugins {
                let traces = self.traces(&plugin.id);
                let lines: Vec<String> = traces
                    .iter()
                    .map(|trace| format!("{:?} {} x{}", trace.did, trace.what, trace.times))
                    .collect();
                add(&format!("{} touched", plugin.id), &lines);
            }
        }
        cut(text)
    }
}
