mod plugin;
mod relay;
mod shell;
mod statusline;

use std::process::ExitCode;

const USAGE: &str = "用法 / usage:
  fuyu plugin <new|build|dev> […]
  fuyu relay <通道 channel> […]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    match args.split_first() {
        Some((first, rest)) if first == "relay" => {
            relay::run(rest);
            ExitCode::SUCCESS
        }
        Some((first, rest)) if first == "plugin" => plugin::run(rest),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
