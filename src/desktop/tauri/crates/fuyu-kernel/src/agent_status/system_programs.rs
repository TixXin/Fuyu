use std::path::Path;

const CMD: &str = "cmd.exe";
const POWERSHELL: &str = "powershell.exe";
const POWERSHELL_DIR: &str = r"WindowsPowerShell\v1.0";

pub struct SystemPrograms {
    pub cmd: String,
    pub powershell: String,
}

impl SystemPrograms {
    pub fn installed() -> Self {
        Self::in_folder(fuyu_platform::win32::known_folder::system().as_deref())
    }

    pub fn by_name() -> Self {
        Self { cmd: CMD.to_string(), powershell: POWERSHELL.to_string() }
    }

    pub fn in_folder(system: Option<&Path>) -> Self {
        let Some(folder) = system.map(Path::to_string_lossy).filter(|folder| needs_no_quotes(folder)) else {
            return Self::by_name();
        };
        let folder = folder.trim_end_matches('\\');
        Self { cmd: format!(r"{folder}\{CMD}"), powershell: format!(r"{folder}\{POWERSHELL_DIR}\{POWERSHELL}") }
    }

    pub fn with_forward_slashes(self) -> Self {
        Self { cmd: self.cmd.replace('\\', "/"), powershell: self.powershell.replace('\\', "/") }
    }
}

fn needs_no_quotes(folder: &str) -> bool {
    let mut chars = folder.chars();
    chars.next().is_some_and(|drive| drive.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && chars.next() == Some('\\')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '\\' | '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_named_in_the_system_folder_on_any_drive() {
        let programs = SystemPrograms::in_folder(Some(Path::new(r"D:\WINNT\system32")));
        assert_eq!(programs.cmd, r"D:\WINNT\system32\cmd.exe");
        assert_eq!(programs.powershell, r"D:\WINNT\system32\WindowsPowerShell\v1.0\powershell.exe");
        assert_eq!(programs.with_forward_slashes().cmd, "D:/WINNT/system32/cmd.exe");
        for unusual in [None, Some(r"C:\My Windows\system32"), Some(r"C:\a&b\system32"), Some(r"\\server\share"), Some("")] {
            assert_eq!(SystemPrograms::in_folder(unusual.map(Path::new)).cmd, "cmd.exe", "{unusual:?}");
        }
    }
}
