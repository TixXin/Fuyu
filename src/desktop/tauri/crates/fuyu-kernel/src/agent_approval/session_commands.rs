#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operands {
    None,
    Paths,
    Script,
}

struct Listed {
    words: &'static [&'static str],
    any_arguments: bool,
    options: &'static [&'static str],
    operands: Operands,
    project_code: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CommandScope<'a> {
    pub shown: &'a str,
    pub prefix: bool,
    pub project_code: bool,
}

const fn git(words: &'static [&'static str], any_arguments: bool, options: &'static [&'static str]) -> Listed {
    Listed { words, any_arguments, options, operands: Operands::Paths, project_code: false }
}

const fn runs(words: &'static [&'static str], options: &'static [&'static str], operands: Operands) -> Listed {
    Listed { words, any_arguments: false, options, operands, project_code: true }
}

const CARGO_TARGETS: &[&str] = &["--workspace", "--all-targets", "--all-features", "--no-default-features", "--release", "--lib", "--locked", "--offline", "--quiet", "-q", "-p"];
const CARGO_CLIPPY: &[&str] =
    &["--workspace", "--all-targets", "--all-features", "--no-default-features", "--release", "--lib", "--locked", "--offline", "--quiet", "-q", "-p", "--", "-D"];

const LISTED: &[Listed] = &[
    git(&["git", "status"], true, &["--short", "-s", "--branch", "-b", "-sb", "--porcelain"]),
    git(&["git", "add"], true, &["--all", "-A", "--update", "-u", "--verbose", "-v"]),
    git(&["git", "diff"], false, &["--stat", "--shortstat", "--numstat", "--name-only", "--name-status", "--cached", "--staged", "--check", "--"]),
    git(&["git", "log"], false, &["--oneline", "--stat", "--graph", "--all", "--decorate", "--name-only", "--name-status", "-p", "-n", "--"]),
    git(&["git", "show"], false, &["--stat", "--name-only", "--name-status", "--oneline"]),
    runs(&["git", "commit"], &["--all", "-a", "--no-edit", "-m", "-am"], Operands::Paths),
    runs(&["cargo", "check"], CARGO_TARGETS, Operands::Paths),
    runs(&["cargo", "test"], CARGO_TARGETS, Operands::Paths),
    runs(&["cargo", "build"], CARGO_TARGETS, Operands::Paths),
    runs(&["cargo", "clippy"], CARGO_CLIPPY, Operands::Paths),
    runs(&["cargo", "fmt"], &["--all", "--check"], Operands::None),
    runs(&["go", "test"], &["-v", "-race", "-short", "-count=1"], Operands::Paths),
    runs(&["go", "build"], &["-v", "-race"], Operands::Paths),
    runs(&["go", "vet"], &["-v"], Operands::Paths),
    runs(&["npm", "test"], &[], Operands::None),
    runs(&["npm", "run"], &[], Operands::Script),
    runs(&["pnpm", "test"], &[], Operands::None),
    runs(&["pnpm", "run"], &[], Operands::Script),
    runs(&["yarn", "test"], &[], Operands::None),
    runs(&["pytest"], &["-q", "-v", "-x"], Operands::Paths),
];

pub(super) fn command_scope(content: &str, prefixes: bool) -> Option<CommandScope<'_>> {
    if let Some(prefix) = content.strip_suffix(" *").or_else(|| content.strip_suffix(":*")) {
        let words: Vec<&str> = prefix.split(' ').collect();
        let listed = LISTED.iter().find(|listed| listed.words == words.as_slice())?;
        return (prefixes && listed.any_arguments).then_some(CommandScope { shown: prefix, prefix: true, project_code: listed.project_code });
    }
    let words: Vec<&str> = content.split(' ').collect();
    let listed = LISTED.iter().find(|listed| words.starts_with(listed.words))?;
    let rest = &words[listed.words.len()..];
    let fits = match listed.operands {
        Operands::Script => matches!(rest, [name] if script_name(name)),
        Operands::None => rest.iter().all(|word| listed.options.contains(word)),
        Operands::Paths => rest.iter().all(|word| listed.options.contains(word) || counts(listed, word) || plain_operand(word)),
    };
    fits.then_some(CommandScope { shown: content, prefix: false, project_code: listed.project_code })
}

fn counts(listed: &Listed, word: &str) -> bool {
    listed.words == ["git", "log"]
        && word.strip_prefix('-').is_some_and(|digits| !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit()))
}

fn script_name(word: &str) -> bool {
    word.starts_with(|ch: char| ch.is_ascii_alphanumeric())
        && word.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '_' | '-' | '.'))
}

fn plain_operand(word: &str) -> bool {
    word.starts_with(|ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_'))
        && word.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '/' | '~'))
        && word.split('/').all(|part| part != "..")
}
