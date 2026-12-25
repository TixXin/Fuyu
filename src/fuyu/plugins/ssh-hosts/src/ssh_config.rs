use std::collections::BTreeSet;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::Text;
use fuyu_system_base::timer::Pace;
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, Contents, Put, Read};
use fuyu_system_machine::process::{Output, Run};

use crate::hosts::{SshTarget, is_valid_alias};
use crate::services::{Disk, Runner};

const CHUNK_BYTES: u64 = 256 << 10;
const RESOLVE_TIMEOUT_MS: u64 = 10_000;

const LEFT_OUT: [&str; 21] = [
    "localforward",
    "remoteforward",
    "dynamicforward",
    "clearallforwardings",
    "exitonforwardfailure",
    "remotecommand",
    "requesttty",
    "sessiontype",
    "stdinnull",
    "forkafterauthentication",
    "controlmaster",
    "controlpath",
    "controlpersist",
    "localcommand",
    "permitlocalcommand",
    "forwardagent",
    "forwardx11",
    "forwardx11trusted",
    "tunnel",
    "proxyjump",
    "loglevel",
];

const ONE_VALUE: [&str; 8] = [
    "identityfile",
    "certificatefile",
    "identityagent",
    "user",
    "pkcs11provider",
    "xauthlocation",
    "revokedhostkeys",
    "setenv",
];

const SEVERAL_PATHS: [&str; 2] = ["userknownhostsfile", "globalknownhostsfile"];

pub async fn read_text_paced(
    fs: &dyn Disk,
    path: &str,
    pace: &mut Pace,
) -> Result<Option<String>, Failure> {
    let mut reader = Text::default();
    loop {
        let request = Read {
            path: path.to_owned(),
            offset: reader.read(),
            length: Some(CHUNK_BYTES),
            blob: false,
        };
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content: Content::Bytes(Bytes(bytes)), size }) => {
                let count = bytes.len();
                let done = reader
                    .add(&bytes, size)
                    .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "invalid utf-8"))?;
                pace.spend(count).await;
                if done {
                    return Ok(Some(reader.done()));
                }
            }
            Ok(Contents { content: Content::Text(whole), .. }) => {
                pace.spend(whole.len()).await;
                return Ok(Some(whole));
            }
            Ok(Contents { content: Content::Blob(_), .. }) => {
                return Err(Failure::new(Failure::BAD_PARAMS, "unexpected blob"));
            }
            Err(failure) if failure.code == Failure::NOT_FOUND && reader.read() == 0 => {
                return Ok(None);
            }
            Err(failure) => return Err(failure),
        }
    }
}

pub fn parse_config_hosts(config: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    let mut seen = BTreeSet::new();
    for line in config.trim_start_matches('\u{feff}').lines() {
        collect_host_line(line, &mut seen, &mut hosts);
    }
    hosts
}

pub async fn parse_config_hosts_paced(config: &str, pace: &mut Pace) -> Vec<String> {
    let mut hosts = Vec::new();
    let mut seen = BTreeSet::new();
    for line in config.trim_start_matches('\u{feff}').lines() {
        collect_host_line(line, &mut seen, &mut hosts);
        pace.spend(line.len().saturating_add(1)).await;
    }
    hosts
}

fn collect_host_line(raw: &str, seen: &mut BTreeSet<String>, hosts: &mut Vec<String>) {
    let without_comment = raw.split('#').next().unwrap_or("").trim();
    let Some((keyword, rest)) = without_comment.split_once(|ch: char| ch.is_whitespace() || ch == '=') else {
        return;
    };
    if !keyword.eq_ignore_ascii_case("host") {
        return;
    }
    for alias in rest.split_whitespace().map(|token| token.trim_matches('"')) {
        if is_valid_alias(alias) && seen.insert(alias.to_owned()) {
            hosts.push(alias.to_owned());
        }
    }
}

fn starts_a_path(text: &str) -> bool {
    let drive = matches!(text.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic());
    drive
        || text == "none"
        || ["/", "\\\\", "~", "%", "__PROGRAMDATA__"]
            .iter()
            .any(|prefix| text.starts_with(prefix))
}

fn quoted_if_spaced(value: &str) -> String {
    if value.contains(char::is_whitespace) && !value.contains('"') {
        format!("\"{}\"", value.replace("\\\\", "\\\\\\\\"))
    } else {
        value.to_owned()
    }
}

pub fn written_value(key: &str, value: &str) -> String {
    if ONE_VALUE.contains(&key) {
        return quoted_if_spaced(value);
    }
    if !SEVERAL_PATHS.contains(&key) {
        return value.to_owned();
    }
    let mut paths: Vec<String> = Vec::new();
    for part in value.split(' ') {
        match paths.last_mut() {
            Some(last) if !starts_a_path(part) => {
                last.push(' ');
                last.push_str(part);
            }
            _ => paths.push(part.to_owned()),
        }
    }
    if !paths.first().is_some_and(|first| starts_a_path(first)) {
        return value.to_owned();
    }
    paths
        .iter()
        .map(|path| quoted_if_spaced(path))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn island_config(resolved: &str, forward_port: Option<u16>) -> String {
    let mut out = String::from(
        "# Written by Fuyu from `ssh -G` each time it connects; changes here are lost.\nHost *\n",
    );
    for line in resolved.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (raw_key, value) = line.split_once(' ').unwrap_or((line, ""));
        let key = raw_key.to_ascii_lowercase();
        if key == "proxyjump" && value != "none" {
            let mut hops: Vec<&str> = value.split(',').collect();
            let last = hops.pop().unwrap_or_default();
            let destination = if last.contains(':') {
                format!("ssh://{last}")
            } else {
                last.to_owned()
            };
            let via = if hops.is_empty() {
                String::new()
            } else {
                format!(" -J {}", hops.join(","))
            };
            out.push_str(&format!(
                "  proxycommand ssh -o ClearAllForwardings=yes{via} -W %h:%p {destination}\n"
            ));
        }
        if !LEFT_OUT.contains(&key.as_str()) {
            out.push_str(&format!("  {key} {}\n", written_value(&key, value)));
        }
    }
    if let Some(port) = forward_port {
        out.push_str(&format!(
            "  remoteforward 127.0.0.1:0 127.0.0.1:{port}\n  exitonforwardfailure no\n  loglevel info\n"
        ));
    }
    out
}

pub fn exit_reason(output: &Output) -> String {
    let reason = output
        .stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    match (output.code, reason.is_empty()) {
        (Some(code), true) => format!("ssh exited with {code}"),
        (Some(code), false) => format!("ssh exited with {code}: {reason}"),
        (None, true) => "ssh was stopped".to_owned(),
        (None, false) => format!("ssh was stopped: {reason}"),
    }
}

pub async fn resolve_and_write(
    process: &dyn Runner,
    fs: &dyn Disk,
    config_name: &str,
    target: &SshTarget,
    forward_port: Option<u16>,
) -> Result<String, String> {
    let mut args = vec!["-G".to_owned()];
    if let Some(port) = target.port {
        args.push("-p".to_owned());
        args.push(port.to_string());
    }
    args.push("--".to_owned());
    args.push(target.destination.clone());
    let run = Run {
        program: "ssh".to_owned(),
        args,
        timeout_ms: Some(RESOLVE_TIMEOUT_MS),
        ..Run::default()
    };
    let output = process
        .run(Caller::default(), run)
        .await
        .map_err(|failure| format!("Failed to start ssh: {}", failure.message))?;
    if output.code != Some(0) {
        return Err(exit_reason(&output));
    }
    let rendered = island_config(&output.stdout, forward_port);
    fs.create_dir(Caller::default(), At { path: "ssh".to_owned() })
        .await
        .map_err(|failure| failure.message)?;
    let relative = format!("ssh/{config_name}.conf");
    fs.write(
        Caller::default(),
        Put {
            path: relative.clone(),
            content: Content::Text(rendered),
        },
    )
    .await
    .map_err(|failure| failure.message)?;
    Ok(relative)
}
