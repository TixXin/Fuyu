use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

use super::{PathCheck, Standing};
use crate::start::AUTOSTART;

pub(super) struct MacAutostart {
    exe: PathBuf,
    identity: String,
    dir: PathBuf,
    exists: PathCheck,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlistEntry {
    pub label: Option<String>,
    pub exe: Option<PathBuf>,
    pub autostart: bool,
    pub run_at_load: bool,
    pub disabled: bool,
}

impl MacAutostart {
    #[cfg_attr(windows, allow(dead_code))]
    pub(super) fn new(exe: PathBuf, identity: &str, dir: PathBuf, exists: PathCheck) -> Self {
        Self {
            exe,
            identity: identity.to_owned(),
            dir,
            exists,
        }
    }

    fn plist_path(&self) -> PathBuf {
        self.dir.join(format!("{}.plist", self.identity))
    }

    fn read_entry(&self) -> io::Result<Option<PlistEntry>> {
        match fs::read_to_string(self.plist_path()) {
            Ok(text) => Ok(parse_plist(&text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn write_plist(&self, disabled: bool) -> io::Result<()> {
        let content = format_plist(&self.identity, &self.exe, disabled)?;
        fs::create_dir_all(&self.dir)?;
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        temp.write_all(content.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist(self.plist_path()).map_err(|error| error.error)?;
        Ok(())
    }

    pub(super) fn standing(&self) -> io::Result<Standing> {
        let Some(entry) = self.read_entry()? else {
            return Ok(Standing::Off);
        };
        if !entry.run_at_load {
            return Ok(Standing::Off);
        }
        let Some(exe) = entry.exe else {
            return Ok(Standing::Off);
        };
        if same_posix_path(&exe, &self.exe) {
            if entry.disabled {
                Ok(Standing::Blocked)
            } else {
                Ok(Standing::On)
            }
        } else {
            Ok(Standing::Elsewhere(exe))
        }
    }

    pub(super) fn set(&self, on: bool) -> io::Result<Standing> {
        if on {
            self.write_plist(false)?;
            let verified = self.standing()?;
            if verified == Standing::On {
                let confirmed = self.read_entry()?.is_some_and(|entry| {
                    entry.autostart
                        && entry
                            .exe
                            .as_deref()
                            .is_some_and(|exe| same_posix_path(exe, &self.exe))
                });
                if !confirmed {
                    return Err(io::Error::other("autostart plist did not persist"));
                }
            }
            return Ok(verified);
        }
        if let Some(entry) = self.read_entry()?
            && entry.run_at_load
            && let Some(exe) = entry.exe
            && !same_posix_path(&exe, &self.exe)
            && (self.exists)(&exe)
        {
            return Ok(Standing::Elsewhere(exe));
        }
        match fs::remove_file(self.plist_path()) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        self.standing()
    }

    pub(super) fn repair(&self) -> io::Result<bool> {
        let Some(entry) = self.read_entry()? else {
            return Ok(false);
        };
        if !entry.run_at_load {
            return Ok(false);
        }
        let Some(exe) = entry.exe else {
            return Ok(false);
        };
        let ours = same_posix_path(&exe, &self.exe);
        let stale = !ours && !(self.exists)(&exe);
        let legacy = ours && !entry.autostart;
        if !stale && !legacy {
            return Ok(false);
        }
        self.write_plist(entry.disabled)?;
        Ok(true)
    }
}

pub(crate) fn same_posix_path(left: &Path, right: &Path) -> bool {
    normalize_posix_path(left) == normalize_posix_path(right)
}

pub(crate) fn normalize_posix_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let absolute = text.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." && !parts.is_empty() && parts.last() != Some(&"..") {
            parts.pop();
        } else if part != ".." || !absolute {
            parts.push(part);
        }
    }
    if absolute {
        format!("/{}", parts.join("/"))
    } else {
        parts.join("/")
    }
}

pub(crate) fn format_plist(identity: &str, exe: &Path, disabled: bool) -> io::Result<String> {
    if identity.is_empty() || identity.contains(['\0', '\r', '\n', '/', '\\']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "autostart identity contains invalid characters",
        ));
    }
    let exe_str = exe.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "executable path is not valid UTF-8",
        )
    })?;
    if exe_str.is_empty() || exe_str.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "executable path contains invalid characters",
        ));
    }
    let label = xml_escape(identity);
    let program = xml_escape(exe_str);
    let arg = xml_escape(AUTOSTART);
    let disabled_entry = if disabled {
        "\t<key>Disabled</key>\n\t<true/>\n"
    } else {
        ""
    };
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>Label</key>\n\
\t<string>{label}</string>\n\
\t<key>ProgramArguments</key>\n\
\t<array>\n\
\t\t<string>{program}</string>\n\
\t\t<string>{arg}</string>\n\
\t</array>\n\
\t<key>RunAtLoad</key>\n\
\t<true/>\n\
{disabled_entry}\
</dict>\n\
</plist>\n"
    ))
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push_str(&rest[amp..]);
            return out;
        };
        let entity = &after[..semi];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                if let Some(ch) = parse_numeric_entity(entity) {
                    out.push(ch);
                } else {
                    out.push('&');
                    out.push_str(entity);
                    out.push(';');
                }
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}

fn parse_numeric_entity(entity: &str) -> Option<char> {
    let digits = entity.strip_prefix('#')?;
    let code = if let Some(hex) = digits.strip_prefix(['x', 'X']) {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        digits.parse::<u32>().ok()?
    };
    char::from_u32(code)
}

#[derive(Debug)]
enum XmlToken {
    Open(String),
    Close(String),
    Empty(String),
    Text(String),
}

fn tokenize_xml(input: &str) -> Option<Vec<XmlToken>> {
    let mut tokens = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<!--") {
            let end = after.find("-->")?;
            rest = &after[end + 3..];
        } else if let Some(after) = rest.strip_prefix("<?") {
            let end = after.find("?>")?;
            rest = &after[end + 2..];
        } else if let Some(after) = rest.strip_prefix("<!") {
            let end = after.find('>')?;
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix('<') {
            let end = after.find('>')?;
            let inside = after[..end].trim();
            rest = &after[end + 1..];
            if let Some(closing) = inside.strip_prefix('/') {
                let name = closing.split_whitespace().next()?;
                tokens.push(XmlToken::Close(name.to_owned()));
            } else if let Some(empty) = inside.strip_suffix('/') {
                let name = empty.split_whitespace().next()?;
                tokens.push(XmlToken::Empty(name.to_owned()));
            } else {
                let name = inside.split_whitespace().next()?;
                tokens.push(XmlToken::Open(name.to_owned()));
            }
        } else {
            let next_tag = rest.find('<').unwrap_or(rest.len());
            let chunk = &rest[..next_tag];
            rest = &rest[next_tag..];
            if !chunk.trim().is_empty() {
                tokens.push(XmlToken::Text(xml_unescape(chunk)));
            }
        }
    }
    Some(tokens)
}

pub(crate) fn parse_plist(input: &str) -> Option<PlistEntry> {
    let tokens = tokenize_xml(input)?;
    let mut index = tokens
        .iter()
        .position(|token| matches!(token, XmlToken::Open(name) if name == "dict"))?
        + 1;
    let mut label = None;
    let mut program_args: Option<Vec<String>> = None;
    let mut program: Option<String> = None;
    let mut run_at_load = false;
    let mut disabled = false;

    while index < tokens.len() {
        match &tokens[index] {
            XmlToken::Close(name) if name == "dict" => break,
            XmlToken::Open(name) if name == "key" => {
                index += 1;
                let key = read_text_element(&tokens, &mut index, "key")?;
                match key.as_str() {
                    "Label" => label = Some(read_string_value(&tokens, &mut index)?),
                    "Program" => program = Some(read_string_value(&tokens, &mut index)?),
                    "ProgramArguments" => {
                        program_args = Some(read_string_array(&tokens, &mut index)?)
                    }
                    "RunAtLoad" => run_at_load = read_bool_value(&tokens, &mut index)?,
                    "Disabled" => disabled = read_bool_value(&tokens, &mut index)?,
                    _ => skip_plist_value(&tokens, &mut index)?,
                }
            }
            _ => return None,
        }
    }

    let (exe, autostart) = if let Some(args) = program_args {
        let mut iter = args.into_iter();
        let exe = iter
            .next()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let autostart = iter.any(|arg| arg == AUTOSTART);
        (exe, autostart)
    } else {
        (
            program.filter(|value| !value.is_empty()).map(PathBuf::from),
            false,
        )
    };

    Some(PlistEntry {
        label,
        exe,
        autostart,
        run_at_load,
        disabled,
    })
}

fn read_text_element(tokens: &[XmlToken], index: &mut usize, tag: &str) -> Option<String> {
    let mut text = String::new();
    while *index < tokens.len() {
        match &tokens[*index] {
            XmlToken::Close(name) if name == tag => {
                *index += 1;
                return Some(text);
            }
            XmlToken::Text(chunk) => {
                text.push_str(chunk);
                *index += 1;
            }
            _ => return None,
        }
    }
    None
}

fn read_string_value(tokens: &[XmlToken], index: &mut usize) -> Option<String> {
    match tokens.get(*index)? {
        XmlToken::Empty(name) if name == "string" => {
            *index += 1;
            Some(String::new())
        }
        XmlToken::Open(name) if name == "string" => {
            *index += 1;
            read_text_element(tokens, index, "string")
        }
        _ => None,
    }
}

fn read_bool_value(tokens: &[XmlToken], index: &mut usize) -> Option<bool> {
    match tokens.get(*index)? {
        XmlToken::Empty(name) if name == "true" => {
            *index += 1;
            Some(true)
        }
        XmlToken::Empty(name) if name == "false" => {
            *index += 1;
            Some(false)
        }
        _ => None,
    }
}

fn read_string_array(tokens: &[XmlToken], index: &mut usize) -> Option<Vec<String>> {
    match tokens.get(*index)? {
        XmlToken::Empty(name) if name == "array" => {
            *index += 1;
            return Some(Vec::new());
        }
        XmlToken::Open(name) if name == "array" => {
            *index += 1;
        }
        _ => return None,
    }
    let mut values = Vec::new();
    while *index < tokens.len() {
        match &tokens[*index] {
            XmlToken::Close(name) if name == "array" => {
                *index += 1;
                return Some(values);
            }
            _ => values.push(read_string_value(tokens, index)?),
        }
    }
    None
}

fn skip_plist_value(tokens: &[XmlToken], index: &mut usize) -> Option<()> {
    match tokens.get(*index)? {
        XmlToken::Empty(_) => {
            *index += 1;
            Some(())
        }
        XmlToken::Open(open) => {
            let target = open.clone();
            *index += 1;
            let mut depth = 1usize;
            while *index < tokens.len() && depth > 0 {
                match &tokens[*index] {
                    XmlToken::Open(name) if name == &target => depth += 1,
                    XmlToken::Close(name) if name == &target => depth -= 1,
                    _ => {}
                }
                *index += 1;
            }
            (depth == 0).then_some(())
        }
        _ => None,
    }
}
