use super::{
    config_file::FILE_NAME,
    script::{decode, find_exe, proxy_env, NOT_FOUND},
};
use fuyu_base::user_error::UserError;

const NO_CONFIG: &str = "NOCONFIG";

pub fn restart_script(path: Option<&str>, proxy: Option<&str>) -> String {
    let mut script = find_exe(path);
    script.push_str(&proxy_env(proxy));
    script.push_str(&format!(
        r#"[ -n "$exe" ] || {{ echo {NOT_FOUND}; exit 0; }}
d="$HOME/.cc-connect"
[ -f "$d/{FILE_NAME}" ] || {{ echo {NO_CONFIG}; exit 0; }}
me=$(id -u)
old=" $(pgrep -u "$me" -x cc-connect 2>/dev/null | tr '\n' ' ') "
kept=
for q in $old; do pp=$(ps -o ppid= -p "$q" 2>/dev/null | tr -d ' '); [ -n "$pp" ] && [ "$pp" != 1 ] && kept=1; done
pkill -u "$me" -x cc-connect 2>/dev/null
if [ -n "$kept" ]; then
  i=0
  while [ $i -lt 15 ]; do
    for q in $(pgrep -u "$me" -x cc-connect 2>/dev/null); do case $old in *" $q "*) ;; *) echo R; exit 0 ;; esac; done
    sleep 1; i=$((i + 1))
  done
fi
i=0
while pgrep -u "$me" -x cc-connect >/dev/null 2>&1 && [ $i -lt 10 ]; do sleep 1; i=$((i + 1)); done
pkill -9 -u "$me" -x cc-connect 2>/dev/null
cd "$HOME" || exit 0
rm -f "$d/fuyu.log"
(umask 077; : > "$d/fuyu.log") && chmod 600 "$d/fuyu.log"
export FUYU_CC_EXE="$exe"
set -- sh -c
command -v bash >/dev/null 2>&1 && set -- bash -lc
command -v setsid >/dev/null 2>&1 && set -- setsid "$@"
nohup "$@" 'PATH="$HOME/.local/bin:$PATH"; exec "$FUYU_CC_EXE" --config "$HOME/.cc-connect/{FILE_NAME}"' >"$d/fuyu.log" 2>&1 </dev/null &
sleep 3
if pgrep -u "$me" -x cc-connect >/dev/null 2>&1; then echo R; else printf 'L %s\n' "$(tail -n 20 "$d/fuyu.log" 2>/dev/null | base64 | tr -d '\n')"; fi
"#
    ));
    script
}

pub fn parse_restart(host: &str, output: &str) -> Result<(), UserError> {
    for line in output.lines() {
        match line {
            "R" => return Ok(()),
            NOT_FOUND => return Err(UserError::new("ccConnect.remoteNotFound", format!("cc-connect was not found on {host}.")).arg("host", host)),
            NO_CONFIG => return Err(UserError::new("ccConnect.remoteNoConfig", format!("cc-connect on {host} has no projects yet.")).arg("host", host)),
            _ => {}
        }
        if let Some(log) = line.strip_prefix("L ") {
            let reason = decode(log).and_then(|text| text.lines().map(str::trim).rfind(|line| !line.is_empty()).map(str::to_string));
            return Err(stopped(host).detail(reason.unwrap_or_default()));
        }
    }
    Err(stopped(host))
}

fn stopped(host: &str) -> UserError {
    UserError::new("ccConnect.remoteStopped", format!("cc-connect on {host} stopped right after starting.")).arg("host", host)
}

#[cfg(test)]
mod tests {
    use super::{parse_restart, restart_script};
    use base64::{engine::general_purpose::STANDARD, Engine};

    #[test]
    fn it_stops_the_old_one_and_starts_through_a_login_shell_in_the_background() {
        let script = restart_script(Some("/opt/cc-connect"), Some("http://127.0.0.1:37897"));
        assert!(script.starts_with("exe='/opt/cc-connect'\n"));
        let stop = script.find("pkill -u \"$me\" -x cc-connect").unwrap();
        let start = script.find("nohup \"$@\"").unwrap();
        assert!(stop < start);
        assert!(script.find("export http_proxy").unwrap() < start, "cc-connect starts with the tunnel's proxy");
        assert!(script.contains("[ -n \"$kept\" ]") && script.find("echo R; exit 0").unwrap() < start, "a cc-connect its own loop brings back is left to that loop");
        assert!(script.contains("command -v bash >/dev/null 2>&1 && set -- bash -lc"));
        assert!(script.contains("exec \"$FUYU_CC_EXE\" --config \"$HOME/.cc-connect/config.toml\"' >\"$d/fuyu.log\" 2>&1 </dev/null &"));
    }

    #[cfg(unix)]
    #[test]
    fn what_cc_connect_makes_keeps_the_users_own_umask_and_only_the_log_is_private() {
        use std::{fs, os::unix::fs::PermissionsExt, process::Command, time::{Duration, Instant}};
        let home = std::env::temp_dir().join(format!("fuyu-cc-remote-run-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let bin = home.join("stubs");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(home.join(".cc-connect")).unwrap();
        fs::write(home.join(".cc-connect/config.toml"), "").unwrap();
        fs::write(home.join(".cc-connect/fuyu.log"), "").unwrap();
        fs::set_permissions(home.join(".cc-connect/fuyu.log"), fs::Permissions::from_mode(0o644)).unwrap();
        let mut opened_before = fs::File::open(home.join(".cc-connect/fuyu.log")).unwrap();
        let program = |path: &std::path::Path, text: &str| {
            fs::write(path, text).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        for (name, text) in [("pgrep", "#!/bin/sh\nexit 1\n"), ("pkill", "#!/bin/sh\nexit 1\n"), ("sleep", "#!/bin/sh\nexit 0\n")] {
            program(&bin.join(name), text);
        }
        let exe = home.join("cc-connect");
        program(&exe, "#!/bin/sh\necho started\nmkdir \"$HOME/project\"\necho code > \"$HOME/project/new.txt\"\ntouch \"$HOME/finished\"\n");
        let script = format!("umask 022\n{}", restart_script(exe.to_str(), Some("http://127.0.0.1:9")));
        let path = format!("{}:/usr/bin:/bin", bin.display());
        assert!(Command::new("/bin/sh").arg("-c").arg(script).env("HOME", &home).env("PATH", path).status().unwrap().success());
        let deadline = Instant::now() + Duration::from_secs(20);
        while !home.join("finished").exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let mode = |name: &str| fs::metadata(home.join(name)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode("project"), 0o755, "others on the server can still open the user's project");
        assert_eq!(mode("project/new.txt"), 0o644);
        assert_eq!(mode(".cc-connect/fuyu.log"), 0o600);
        assert!(fs::read_to_string(home.join(".cc-connect/fuyu.log")).unwrap().contains("started"));
        assert_eq!(std::io::read_to_string(&mut opened_before).unwrap(), "", "whoever had the old log open does not see the new one");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn the_answer_is_running_or_the_reason_it_is_not() {
        assert!(parse_restart("pc", "R\n").is_ok());
        assert_eq!(parse_restart("pc", "NOTFOUND\n").unwrap_err().code(), "ccConnect.remoteNotFound");
        assert_eq!(parse_restart("pc", "NOCONFIG\n").unwrap_err().code(), "ccConnect.remoteNoConfig");
        let log = STANDARD.encode("starting\nError: bad token\n\n");
        let error = parse_restart("pc", &format!("L {log}\n")).unwrap_err();
        assert_eq!(error.code(), "ccConnect.remoteStopped");
        assert!(format!("{error:?}").contains("Error: bad token"));
        assert_eq!(parse_restart("pc", "").unwrap_err().code(), "ccConnect.remoteStopped");
    }
}
