mod activity;
mod activity_cli;
mod activity_tool;
mod api;
mod ask_tool;
mod clipboard_tool;
mod config;
mod http;
mod mcp;
mod plugin_tools;
mod todo_tools;
mod tools;

use std::io::{BufReader, Write};
use std::path::PathBuf;

const USAGE: &str = "fuyu: talk to the Fuyu island on this computer through its local API

Usage:
  fuyu mcp [--config <local-api.json>]      Serve Fuyu's tools to an AI agent over MCP (stdio)
  fuyu health [--config <local-api.json>]   Check that Fuyu's local API answers
  fuyu activity <start|update|end|wait|list> ...
                                           Show ongoing work on the island (fuyu activity --help)
  fuyu --version

Switch the local API on in Fuyu > Settings > Local API first.";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Mcp(Option<PathBuf>),
    Health(Option<PathBuf>),
    Activity(activity_cli::Invocation),
    ActivityHelp,
    Version,
    Help,
}

fn parse(args: &[String]) -> Result<Command, String> {
    let Some((first, rest)) = args.split_first() else { return Ok(Command::Help) };
    let config = || -> Result<Option<PathBuf>, String> {
        match rest {
            [] => Ok(None),
            [flag, path] if flag == "--config" && !path.is_empty() => Ok(Some(PathBuf::from(path))),
            [flag] if flag == "--config" => Err("--config needs the path of local-api.json".to_string()),
            [other, ..] => Err(format!("unknown option {other}")),
        }
    };
    match first.as_str() {
        "mcp" => config().map(Command::Mcp),
        "health" => config().map(Command::Health),
        "activity" if rest.is_empty() || matches!(rest[0].as_str(), "--help" | "-h" | "help") => Ok(Command::ActivityHelp),
        "activity" => activity_cli::parse(rest).map(Command::Activity),
        "--version" | "-V" | "version" => Ok(Command::Version),
        "--help" | "-h" | "help" => Ok(Command::Help),
        other => Err(format!("unknown command {other}")),
    }
}

fn client(explicit: Option<PathBuf>) -> api::Client {
    api::Client::new(config::locate(&config::Places::from_system(explicit)))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match parse(&args) {
        Ok(Command::Mcp(explicit)) => {
            let stdin = std::io::stdin();
            mcp::serve(BufReader::new(stdin.lock()), Box::new(std::io::stdout()), client(explicit))
        }
        Ok(Command::Health(explicit)) => match client(explicit).call("GET", "/v1/health", None, api::Needs::Nothing) {
            Ok(data) => {
                println!("{}", serde_json::to_string_pretty(&data).unwrap_or_default());
                0
            }
            Err(error) => {
                eprintln!("{error}");
                1
            }
        },
        Ok(Command::Activity(invocation)) => activity_cli::run(&client(invocation.config), invocation.run),
        Ok(Command::ActivityHelp) => {
            println!("{}", activity_cli::USAGE);
            0
        }
        Err(error) if args.first().is_some_and(|first| first == "activity") => {
            eprintln!("fuyu activity: {error}\n\n{}", activity_cli::USAGE);
            2
        }
        Ok(Command::Version) => {
            println!("fuyu {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Ok(Command::Help) => {
            println!("{USAGE}");
            0
        }
        Err(error) => {
            eprintln!("fuyu: {error}\n\n{USAGE}");
            2
        }
    };
    let _ = std::io::stdout().flush();
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn parses_commands_and_config() {
        assert_eq!(parse(&args(&["mcp"])), Ok(Command::Mcp(None)));
        assert_eq!(parse(&args(&["mcp", "--config", "/x/local-api.json"])), Ok(Command::Mcp(Some(PathBuf::from("/x/local-api.json")))));
        assert_eq!(parse(&args(&["health"])), Ok(Command::Health(None)));
        assert_eq!(parse(&args(&[])), Ok(Command::Help));
        assert_eq!(parse(&args(&["--version"])), Ok(Command::Version));
        assert!(parse(&args(&["mcp", "--config"])).is_err());
        assert!(parse(&args(&["mcp", "--port", "1"])).is_err());
        assert!(parse(&args(&["serve"])).is_err());
    }
}
