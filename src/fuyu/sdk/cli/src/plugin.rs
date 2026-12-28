use std::path::PathBuf;
use std::process::ExitCode;

use fuyu_command::{Diagnostic, Failed, Options, Report, Sdk, Signing, build, check, dev, docs, keygen, node, scaffold_with, sign};

const USAGE: &str = "用法 / usage:
  fuyu plugin new <文件夹 dir> [--runtime rust] [--template basic|page|settings|service|command] [--author <名字 name>] [--sdk <开发包目录 sdk dir>]
  fuyu plugin new <文件夹 dir> --runtime node [--author <名字 name>] [--sdk <开发包目录 sdk dir>]
  fuyu plugin check <文件夹 dir> [--json] [--target-dir <dir>] [--out <dir>]
  fuyu plugin check [--json]  (Node 插件目录内 / in a Node plugin directory)
  fuyu plugin docs [<服务或接入点 service or point>]
  fuyu plugin build [<文件夹 dir>] [--target-dir <dir>] [--out <dir>]
  fuyu plugin pack <构建目录 build dir> --out <文件 file.fuyu>  (本地未审核包 / unreviewed local package)
    示例 / example: fuyu plugin pack out/demo --out demo.fuyu
  fuyu plugin dev [<文件夹 dir>] [--app <主程序 app exe>] [--target-dir <dir>] [--out <dir>]
  fuyu plugin keygen [--key <文件 file>]  (生成一次作者钥匙 / create your author key once)
  fuyu plugin sign [<文件夹 dir>] [--commit <rev>] [--repository <url>] [--key <file>]
                   (给投稿的提交签名 / sign a commit for the market)";

pub fn run(args: &[String]) -> ExitCode {
    if args.first().is_some_and(|first| matches!(first.as_str(), "--help" | "-h" | "help")) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match command(args.to_vec()) {
        Ok(status) => status,
        Err(failed) => {
            eprintln!("{failed}");
            ExitCode::FAILURE
        }
    }
}

fn command(mut args: Vec<String>) -> Result<ExitCode, Failed> {
    let usage = || Failed(USAGE.to_owned());
    if args.is_empty() {
        return Err(usage());
    }
    let command = args.remove(0);
    if command == "check" {
        return check_plugin(args);
    }
    if command == "pack" {
        if matches!(args.as_slice(), [arg] if arg == "--help" || arg == "-h") {
            println!("{USAGE}");
            return Ok(ExitCode::SUCCESS);
        }
        let out = flag(&mut args, "--out")?.filter(|s| !s.starts_with('-')).ok_or_else(usage)?;
        let dir = directory(args)?.filter(|p| !p.as_os_str().is_empty()).ok_or_else(usage)?;
        let packed = fuyu_command::pack(&dir, std::path::Path::new(&out))?;
        for warning in &packed.warnings {
            eprintln!("提醒 / warning: {warning}");
        }
        println!("{packed}");
        return Ok(ExitCode::SUCCESS);
    }
    if command == "keygen" {
        let file = flag(&mut args, "--key")?.map(PathBuf::from);
        if !args.is_empty() {
            return Err(usage());
        }
        let (file, key) = keygen(file.as_deref())?;
        eprintln!("钥匙写到了，备份好 / key written, back it up: {}", file.display());
        println!("{key:#}");
        return Ok(ExitCode::SUCCESS);
    }
    if command == "sign" {
        let commit = flag(&mut args, "--commit")?;
        let repository = flag(&mut args, "--repository")?;
        let key = flag(&mut args, "--key")?.map(PathBuf::from);
        let dir = directory(args)?.unwrap_or_else(|| PathBuf::from("."));
        println!("{:#}", sign(&Signing { dir, commit, repository, key })?);
        return Ok(ExitCode::SUCCESS);
    }
    if command == "docs" {
        if args.len() > 1 || args.first().is_some_and(|arg| arg.starts_with('-')) {
            return Err(usage());
        }
        println!("{}", docs(args.first().map(String::as_str))?);
        return Ok(ExitCode::SUCCESS);
    }
    if command == "new" {
        let runtime = flag(&mut args, "--runtime")?;
        let template = flag(&mut args, "--template")?;
        let author = flag(&mut args, "--author")?;
        let sdk = flag(&mut args, "--sdk")?;
        let dir = directory(args)?.ok_or_else(usage)?;
        match runtime.as_deref() {
            Some("node") if template.is_none() => {
                node::scaffold(&dir, author.as_deref().unwrap_or("me"), sdk.as_deref())?;
                println!("建好了 / created: {}", dir.display());
                return Ok(ExitCode::SUCCESS);
            }
            None | Some("rust") => {}
            _ => return Err(usage()),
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
        scaffold_with(&dir, author.as_deref().unwrap_or(default_author), &sdk, template.as_deref().unwrap_or("page"))?;
        println!("建好了 / created: {}", dir.display());
        return Ok(ExitCode::SUCCESS);
    }
    let app = if command == "dev" {
        flag(&mut args, "--app")?.map(PathBuf::from).or_else(|| std::env::var_os("FUYU_APP").map(PathBuf::from))
    } else {
        None
    };
    let options = options(args, false)?;
    if let Some(out) = &options.out {
        let source = options.dir.canonicalize()?;
        let output = std::path::absolute(out)?;
        let closest = output.ancestors().find(|part| part.exists()).map(std::path::Path::canonicalize).transpose()?;
        if let Some(parent) = closest
            && ((out.exists() && parent == source) || ["assets", "text", "src", "dist"].iter().any(|name| parent.starts_with(source.join(name))))
        {
            return Err(Failed("请把 --out 指到独立的打包目录 / choose a separate output directory".into()));
        }
    }
    match command.as_str() {
        "build" => {
            let done = build(&options)?;
            println!("{done}");
        }
        "dev" => dev(&options, app.as_deref())?,
        _ => return Err(usage()),
    }
    Ok(ExitCode::SUCCESS)
}

fn directory(mut args: Vec<String>) -> Result<Option<PathBuf>, Failed> {
    if args.len() > 1 || args.first().is_some_and(|arg| arg.starts_with('-')) {
        return Err(Failed(USAGE.into()));
    }
    Ok(args.pop().map(PathBuf::from))
}

fn options(mut args: Vec<String>, required: bool) -> Result<Options, Failed> {
    let target_dir = flag(&mut args, "--target-dir")?.map(PathBuf::from);
    let out = flag(&mut args, "--out")?.map(PathBuf::from);
    let dir = match directory(args)? {
        Some(dir) => dir,
        None if required && !node::selected(std::path::Path::new(".")) => return Err(Failed(USAGE.into())),
        None => PathBuf::from("."),
    };
    Ok(Options { dir, target_dir, out })
}

fn flag(args: &mut Vec<String>, name: &str) -> Result<Option<String>, Failed> {
    let Some(at) = args.iter().position(|arg| arg == name) else { return Ok(None) };
    if args.get(at + 1).is_none_or(|value| value.is_empty() || value.starts_with("--")) {
        return Err(Failed(format!("{name} 后面要跟值 / needs a value\n{USAGE}")));
    }
    let value = args.remove(at + 1);
    args.remove(at);
    Ok(Some(value))
}

fn check_plugin(mut args: Vec<String>) -> Result<ExitCode, Failed> {
    let json = args.iter().position(|arg| arg == "--json").map(|index| args.remove(index)).is_some();
    let options = options(args, true)?;
    let dir = &options.dir;
    let packed = !dir.join("Cargo.toml").exists() && dir.join("plugin.toml").is_file();
    let report = if !packed && node::selected(dir) {
        let result = node::check(dir);
        if !json {
            result?;
            println!("检查通过 / checked: {}", dir.display());
            return Ok(ExitCode::SUCCESS);
        }
        let mut report = Report::default();
        if let Err(error) = result {
            report.errors.push(Diagnostic {
                file: dir.clone(),
                line: 1,
                message: error.0,
                fix: "按提示修正 Node 插件后重新检查 / fix the reported Node plugin error and check again".into(),
            });
        }
        report
    } else {
        check(&options)
    };
    let ok = report.errors.is_empty();
    if json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        for (label, entries) in [("错误 / error", &report.errors), ("提醒 / warning", &report.warnings)] {
            for issue in entries {
                eprintln!("{}:{}: {label}: {}\n  {}", issue.file.display(), issue.line, issue.message, issue.fix);
            }
        }
        match report.wasm_bytes {
            Some(bytes) => println!("plugin.wasm: {bytes} 字节 / bytes"),
            None => println!("未量 wasm 体积 / wasm size not measured"),
        }
        if ok {
            println!("检查通过 / check passed");
        }
    }
    Ok(if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
