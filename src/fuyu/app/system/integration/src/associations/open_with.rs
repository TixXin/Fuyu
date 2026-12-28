use app_system_base::{Error, Result};

pub(super) const CLASS: &str = "Fuyu.ActionFile";
const OURS: [&str; 2] = [CLASS, "Fuyu.File.Open"];
const OWN_TYPE: &str = ".fuyuaction";
const NEVER_A_DEFAULT: &str = "AllowSilentDefaultTakeOver";
const PROGRAMS_WITHOUT_A_DEFAULT: usize = 2;
const CHOICES: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts";

pub(super) trait Classes {
    fn chosen(&self, key: &str) -> Option<String>;
    fn text(&self, class: &str) -> Option<String>;
    fn values(&self, class: &str) -> Vec<String>;
    fn subkeys(&self, class: &str) -> Vec<String>;
}

#[derive(PartialEq, Eq)]
enum Standing {
    OpensHere,
    MayJoin,
    WouldChange,
}

fn opens_files(classes: &dyn Classes, class: &str) -> bool {
    !class.is_empty() && !classes.subkeys(&format!(r"{class}\shell")).is_empty()
}

fn opens_here(classes: &dyn Classes, ext: &str, command: &str) -> bool {
    classes
        .text(ext)
        .filter(|class| !class.is_empty())
        .and_then(|class| classes.text(&format!(r"{class}\shell\open\command")))
        .is_some_and(|theirs| theirs.eq_ignore_ascii_case(command))
}

fn chosen_by_the_user(classes: &dyn Classes, ext: &str) -> bool {
    ["UserChoice", r"UserChoiceLatest\ProgId"].iter().any(|kept| {
        classes
            .chosen(&format!(r"{CHOICES}\{ext}\{kept}"))
            .is_some_and(|class| class.eq_ignore_ascii_case(CLASS) || opens_files(classes, &class))
    })
}

fn other_programs(classes: &dyn Classes, ext: &str) -> usize {
    let mut listed = classes.values(&format!(r"{ext}\OpenWithProgids"));
    listed.extend(classes.text(ext));
    let mut others: Vec<String> = Vec::new();
    for class in listed {
        let known = OURS
            .into_iter()
            .chain(others.iter().map(String::as_str))
            .any(|name| name.eq_ignore_ascii_case(&class));
        if !known
            && opens_files(classes, &class)
            && !classes.values(&class).iter().any(|name| name == NEVER_A_DEFAULT)
        {
            others.push(class);
        }
    }
    others.len()
}

fn standing(classes: &dyn Classes, ext: &str, command: &str) -> Standing {
    if opens_here(classes, ext, command) {
        return Standing::OpensHere;
    }
    let others = other_programs(classes, ext);
    if chosen_by_the_user(classes, ext)
        || others >= PROGRAMS_WITHOUT_A_DEFAULT
        || (others == 0 && ext == OWN_TYPE)
    {
        Standing::MayJoin
    } else {
        Standing::WouldChange
    }
}

pub(super) fn to_add<'a>(
    classes: &dyn Classes,
    types: &'a [String],
    command: &str,
) -> Result<Vec<&'a str>> {
    let mut wanted = Vec::new();
    for ext in types {
        match standing(classes, ext, command) {
            Standing::OpensHere => {}
            Standing::MayJoin => wanted.push(ext.as_str()),
            Standing::WouldChange => {
                return Err(Error::unsupported(format!(
                    "listing Fuyu for {ext} files would change what opens them"
                )));
            }
        }
    }
    Ok(wanted)
}

pub(super) fn may_stay(classes: &dyn Classes, ext: &str, command: &str) -> bool {
    standing(classes, ext, command) == Standing::MayJoin
}
