use std::{ffi::OsString, io::Write, path::Path};

pub(crate) use fuyu_kernel::profile::cli::{check_file, parse, run, Failure, EXIT_OK};

fn say(result: &Result<String, Failure>) {
    #[cfg(windows)]
    crate::win32::parent_console::attach();
    match result {
        Ok(message) => {
            let mut out = std::io::stdout();
            let _ = writeln!(out, "{message}");
            let _ = out.flush();
        }
        Err(failure) => {
            let mut err = std::io::stderr();
            let _ = writeln!(err, "fuyu: {}", failure.message);
            let _ = err.flush();
        }
    }
}

#[cfg(windows)]
pub(crate) fn only_answers() -> bool {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    parse(&args, None).is_some_and(|result| !matches!(result, Ok(fuyu_kernel::profile::cli::Command::Hand(_))))
}

pub(crate) fn run_from_args(home: Option<&Path>) -> Option<i32> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let cwd = std::env::current_dir().ok();
    let result = match parse(&args, cwd.as_deref())? {
        Ok(command) => run(command, home, env!("CARGO_PKG_VERSION"))?,
        Err(failure) => Err(failure),
    };
    say(&result);
    Some(match result {
        Ok(_) => EXIT_OK,
        Err(failure) => failure.code,
    })
}
