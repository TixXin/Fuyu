use std::path::PathBuf;
use std::process::ExitCode;

use fuyu_command::{Failed, Options, Sdk, build, dev, scaffold};

const USAGE: &str = "用法 / usage:
  fuyu plugin new <文件夹 dir> [--runtime rust|node] [--author <名字 name>] [--sdk <开发包目录 sdk dir>]
  fuyu plugin check [<文件夹 dir>]
  fuyu plugin build [<文件夹 dir>] [--target-dir <dir>] [--out <dir>]
  fuyu plugin dev [<文件夹 dir>] [--app <主程序 app exe>] [--target-dir <dir>] [--out <dir>]";

pub fn run(args: &[String]) -> ExitCode {
    if args.first().is_some_and(|first| matches!(first.as_str(), "--help" | "-h" | "help")) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match command(args.to_vec()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failed) => {
            eprintln!("{failed}");
            ExitCode::FAILURE
        }
    }
}

fn command(mut args: Vec<String>) -> Result<(), Failed> {
    let usage = || Failed(USAGE.to_owned());
    if args.is_empty() {
        return Err(usage());
    }
    let command = args.remove(0);
    let runtime = flag(&mut args, "--runtime")?;
    if let Some(value) = &runtime
        && (command != "new" || !matches!(value.as_str(), "node" | "rust"))
    {
        return Err(usage());
    }
    let author = flag(&mut args, "--author")?;
    let sdk = flag(&mut args, "--sdk")?;
    let target_dir = flag(&mut args, "--target-dir")?.map(PathBuf::from);
    let out = flag(&mut args, "--out")?.map(PathBuf::from);
    let app = flag(&mut args, "--app")?.map(PathBuf::from).or_else(|| std::env::var_os("FUYU_APP").map(PathBuf::from));
    if args.len() > 1 || args.first().is_some_and(|arg| arg.starts_with('-')) {
        return Err(usage());
    }
    let dir = args.pop().map(PathBuf::from);
    let options = Options { dir: dir.clone().unwrap_or_else(|| PathBuf::from(".")), target_dir, out };
    match command.as_str() {
        "new" => {
            let dir = dir.ok_or_else(usage)?;
            if runtime.as_deref() == Some("node") {
                fuyu_command::node::scaffold(&dir, author.as_deref().unwrap_or("me"), sdk.as_deref())?;
                println!("建好了 / created: {}", dir.display());
                return Ok(());
            }
            let inside = dir.parent().and_then(|plugins| {
                let named = plugins.file_name().is_some_and(|name| name == "plugins");
                let root = plugins.parent().unwrap_or(plugins);
                let workspace = std::fs::read_to_string(root.join("Cargo.toml")).is_ok_and(|text| text.contains("[workspace]"));
                (named && workspace).then_some(Sdk::Workspace)
            });
            let sdk = match (sdk, inside) {
                (Some(path), _) => Sdk::Path(std::path::absolute(path)?),
                (None, Some(inside)) => inside,
                (None, None) => Sdk::Version(env!("CARGO_PKG_VERSION").to_owned()),
            };
            let default_author = if matches!(sdk, Sdk::Workspace) { "fuyu" } else { "me" };
            scaffold(&dir, author.as_deref().unwrap_or(default_author), &sdk)?;
            println!("建好了 / created: {}", dir.display());
            Ok(())
        }
        "check" if fuyu_command::node::selected(&options.dir) => {
            fuyu_command::node::check(&options.dir)?;
            println!("检查通过 / checked: {}", options.dir.display());
            Ok(())
        }
        "build" => {
            let done = build(&options)?;
            println!("{done}");
            Ok(())
        }
        "dev" => dev(&options, app.as_deref()),
        _ => Err(usage()),
    }
}

fn flag(args: &mut Vec<String>, name: &str) -> Result<Option<String>, Failed> {
    let Some(at) = args.iter().position(|arg| arg == name) else { return Ok(None) };
    if at + 1 >= args.len() {
        return Err(Failed(format!("{name} 后面要跟值 / needs a value\n{USAGE}")));
    }
    let value = args.remove(at + 1);
    args.remove(at);
    Ok(Some(value))
}
