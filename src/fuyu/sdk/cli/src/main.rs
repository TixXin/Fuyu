mod activity;
mod local_api;
mod mcp;
mod plugin;
mod relay;
mod shell;
mod statusline;

use std::ffi::OsString;
use std::io::BufReader;
use std::path::PathBuf;
use std::process::ExitCode;

use activity::command::{self, Order};
use local_api::{LocalApi, Needs};

const USAGE: &str = "fuyu: talk to the Fuyu island on this computer through its local API

Usage:
  fuyu mcp [--config <local-api.json>]      Serve Fuyu's tools to an AI agent over MCP (stdio)
  fuyu health [--config <local-api.json>]   Check that Fuyu's local API answers
  fuyu activity <start|update|end|wait|list> ...
                                           Show ongoing work on the island (fuyu activity --help)
  fuyu plugin <new|check|build|pack|dev|docs|keygen|sign> ... Make a plugin for Fuyu (fuyu plugin --help)
  fuyu --version

For health, activity and mcp, switch on Fuyu > Settings > Local API first.";
const WRONG_USAGE: u8 = 2;
const NOT_TEXT: u8 = 101;

fn main() -> ExitCode {
    let given: Vec<OsString> = std::env::args_os().skip(1).collect();
    match given.split_first() {
        Some((first, rest)) if first == "relay" => {
            relay::run(&as_text(rest));
            ExitCode::SUCCESS
        }
        Some((first, rest)) if first == "plugin" => plugin::run(&as_text(rest)),
        _ => match given.into_iter().map(OsString::into_string).collect::<Result<Vec<_>, _>>() {
            Ok(args) => obey(&args),
            Err(cut) => {
                eprintln!("fuyu: the argument {cut:?} is not valid text");
                ExitCode::from(NOT_TEXT)
            }
        },
    }
}

fn as_text(args: &[OsString]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
}

fn obey(args: &[String]) -> ExitCode {
    let (first, rest) = args.split_first().map_or(("help", &[][..]), |(first, rest)| (first.as_str(), rest));
    match first {
        "activity" => activity(rest),
        "mcp" => with_settings(rest, serve),
        "health" => with_settings(rest, health),
        "--version" | "-V" | "version" => say(&format!("fuyu {}", env!("CARGO_PKG_VERSION"))),
        "--help" | "-h" | "help" => say(USAGE),
        other => refuse("fuyu", &format!("unknown command {other}"), USAGE),
    }
}

fn say(words: &str) -> ExitCode {
    println!("{words}");
    ExitCode::SUCCESS
}

fn refuse(name: &str, why: &str, usage: &str) -> ExitCode {
    eprintln!("{name}: {why}\n\n{usage}");
    ExitCode::from(WRONG_USAGE)
}

fn with_settings(args: &[String], work: impl FnOnce(LocalApi) -> ExitCode) -> ExitCode {
    let settings = match args {
        [] => None,
        [flag, path] if flag == "--config" && !path.is_empty() => Some(PathBuf::from(path)),
        [flag] if flag == "--config" => return refuse("fuyu", "--config needs the path of local-api.json", USAGE),
        [other, ..] => return refuse("fuyu", &format!("unknown option {other}"), USAGE),
    };
    work(LocalApi::new(settings))
}

fn serve(api: LocalApi) -> ExitCode {
    mcp::serve(BufReader::new(std::io::stdin().lock()), std::io::stdout(), api);
    ExitCode::SUCCESS
}

fn health(api: LocalApi) -> ExitCode {
    match api.call("GET", "/v1/health", None, Needs::Nothing) {
        Ok(data) => say(&format!("{data:#}")),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn activity(args: &[String]) -> ExitCode {
    if args.first().is_none_or(|first| matches!(first.as_str(), "--help" | "-h" | "help")) {
        return say(command::USAGE);
    }
    match Order::read(args) {
        Ok(order) => order.carry_out(),
        Err(why) => refuse("fuyu activity", &why, command::USAGE),
    }
}
