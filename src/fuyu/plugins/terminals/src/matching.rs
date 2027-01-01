use fuyu_plugin::api::Caller;
use fuyu_system_desktop::windows::Windows;

const MAX_ANCESTORS: usize = 4;

const EDITORS: &[&str] = &[
    "visual studio code",
    "visual studio code - insiders",
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "trae",
    "trae cn",
    "kiro",
    "vscodium",
    "zed",
    "intellij idea",
    "pycharm",
    "webstorm",
    "rustrover",
    "idea64",
    "pycharm64",
    "webstorm64",
    "rustrover64",
    "antigravity",
    "antigravity ide",
    "antigravity-ide",
    "workbuddy",
    "workbuddy-app",
    "workbuddy ai",
    "workbuddyai",
    "workbuddyai-app",
    "zcode",
];

const TERMINALS: &[&str] = &[
    "terminal",
    "iterm",
    "iterm2",
    "ghostty",
    "wezterm",
    "windowsterminal",
    "wezterm-gui",
    "alacritty",
    "warp",
    "tabby",
    "conemu64",
    "mintty",
    "powershell",
    "pwsh",
    "cmd",
];

pub const WINDOWS_TERMINAL: &str = "windowsterminal";

pub const NOT_SESSION_HOSTS: &[&str] =
    &["explorer", "sihost", "svchost", "services", "winlogon", "launchd", "finder", "dock", "loginwindow"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub id: u64,
    pub pid: u32,
    pub title: String,
    pub app: String,
    pub path: String,
}

pub async fn candidates(windows: &dyn Windows) -> Vec<Candidate> {
    let windows = windows.list(Caller::default(), ()).await.unwrap_or_default();
    windows
        .into_iter()
        .filter_map(|window| {
            let app = window.app.filter(|app| !app.own)?;
            Some(Candidate {
                id: window.id,
                pid: window.pid,
                title: window.title,
                app: app.name.to_lowercase(),
                path: app.path,
            })
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct Hints {
    pub folder: Option<String>,
    pub ancestors: Vec<String>,
    pub title: String,
    pub is_codex: bool,
}

impl Hints {
    pub fn new(folder: &str, title: &str, agent: &str) -> Self {
        let mut names = folder
            .trim_end_matches(['\\', '/'])
            .split(['\\', '/'])
            .filter(|part| !part.is_empty() && !part.ends_with(':'))
            .rev()
            .map(str::to_string);
        let folder = names.next();
        Self { folder, ancestors: names.take(MAX_ANCESTORS).collect(), title: title.to_string(), is_codex: agent == "codex" }
    }
}

pub fn best_window(candidates: &[Candidate], hints: &Hints) -> Option<usize> {
    let folder = hints.folder.as_deref().map(str::to_lowercase).filter(|folder| !folder.is_empty());
    let title = hints.title.trim_end_matches('…').trim().to_lowercase();
    let title = (title.chars().count() >= 2).then_some(title);

    let score = |candidate: &Candidate| {
        let window = candidate.title.to_lowercase();
        let is_editor = EDITORS.contains(&candidate.app.as_str());
        let is_terminal = TERMINALS.contains(&candidate.app.as_str());
        let has_title = title.as_ref().is_some_and(|title| window.contains(title));
        let has_folder = |matches: fn(&str, &str) -> bool| folder.as_ref().is_some_and(|folder| matches(&window, folder));
        let has_ancestor = || hints.ancestors.iter().any(|above| segment_names_folder(&window, &above.to_lowercase()));
        match () {
            _ if (is_editor || is_terminal) && has_title => 4,
            _ if is_editor && has_folder(segment_names_folder) => 3,
            _ if is_terminal && has_folder(path_names_folder) => 2,
            _ if is_editor && has_ancestor() => 2,
            _ if hints.is_codex && candidate.app == "codex" => 1,
            _ => 0,
        }
    };

    let mut best: Option<(usize, u8)> = None;
    for (index, candidate) in candidates.iter().enumerate() {
        let found = score(candidate);
        if found > best.map_or(0, |(_, score)| score) {
            best = Some((index, found));
        }
    }
    best.map(|(index, _)| index)
}

fn best_of(candidates: &[Candidate], indices: &[usize], hints: &Hints) -> Option<usize> {
    let subset: Vec<Candidate> = indices.iter().map(|&at| candidates[at].clone()).collect();
    best_window(&subset, hints).map(|at| indices[at])
}

pub fn preferred_window(candidates: &[Candidate], hints: &Hints, prefer: &[String]) -> Option<usize> {
    prefer.iter().find_map(|app| {
        let owned: Vec<usize> = (0..candidates.len()).filter(|&at| candidates[at].app == *app).collect();
        best_of(candidates, &owned, hints).or_else(|| owned.first().copied())
    })
}

pub fn window_of_processes(candidates: &[Candidate], processes: &[u32], hints: &Hints) -> Option<usize> {
    processes.iter().find_map(|pid| {
        let owned: Vec<usize> = (0..candidates.len())
            .filter(|&at| candidates[at].pid == *pid)
            .filter(|&at| !NOT_SESSION_HOSTS.contains(&candidates[at].app.as_str()))
            .collect();
        let first = *owned.first()?;
        Some(best_of(candidates, &owned, hints).unwrap_or(first))
    })
}

pub fn sure_window(candidates: &[Candidate], processes: &[u32], hints: &Hints) -> Option<usize> {
    let owned = processes.iter().find_map(|pid| {
        let of_pid = |at: &usize| {
            let one: &Candidate = &candidates[*at];
            one.pid == *pid && !NOT_SESSION_HOSTS.contains(&one.app.as_str())
        };
        Some((0..candidates.len()).filter(of_pid).collect::<Vec<_>>()).filter(|found| !found.is_empty())
    })?;
    let only = |found: Vec<usize>| if let [one] = found[..] { Some(one) } else { None };
    let matching = |at: &usize| best_window(std::slice::from_ref(&candidates[*at]), hints).is_some();
    let named = |at: &usize| !candidates[*at].title.trim().is_empty();
    only(owned.clone())
        .or_else(|| only(owned.iter().copied().filter(matching).collect()))
        .or_else(|| only(owned.into_iter().filter(named).collect()))
}

pub fn is_ambiguous_terminal(candidates: &[Candidate], index: usize, hints: &Hints) -> bool {
    let Some(chosen) = candidates.get(index).filter(|chosen| chosen.app == WINDOWS_TERMINAL) else {
        return false;
    };
    let siblings = candidates.iter().filter(|other| other.app == chosen.app && other.pid == chosen.pid).count();
    siblings > 1 && best_window(std::slice::from_ref(chosen), hints).is_none()
}

pub fn bare_segment(segment: &str) -> &str {
    let mut text = segment.trim().trim_start_matches(['●', '•', '*']).trim();
    let remote = text.rsplit_once(" [").filter(|(_, label)| label.ends_with(']') && label.contains(": "));
    if let Some((name, _)) = remote {
        text = name.trim();
    }
    for marker in [" (workspace)", " (工作区)", " [administrator]", " [管理员]"] {
        text = text.strip_suffix(marker).unwrap_or(text).trim();
    }
    text
}

fn segment_names_folder(window: &str, folder: &str) -> bool {
    window.split(" - ").flat_map(|segment| segment.split(" — ")).any(|segment| bare_segment(segment) == folder)
}

fn path_names_folder(window: &str, folder: &str) -> bool {
    window.split([' ', '\\', '/']).any(|part| part.trim_matches([':', '>', '-', '—']) == folder)
        || segment_names_folder(window, folder)
}

fn bare_title(title: &str) -> String {
    title.trim_start_matches(|c: char| !c.is_alphanumeric()).trim().trim_end_matches('…').trim().to_lowercase()
}

pub fn tab_shows_title(tab: &str, title: &str) -> bool {
    let wanted = bare_title(title);
    if wanted.chars().count() < 2 {
        return false;
    }
    let tab = bare_title(tab);
    tab == wanted || (title.trim_end().ends_with('…') && tab.starts_with(&wanted))
}

pub fn only_tab_titled<'a>(tabs: impl IntoIterator<Item = &'a str>, title: &str) -> Option<usize> {
    let mut matches = tabs.into_iter().enumerate().filter(|(_, tab)| tab_shows_title(tab, title));
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index)
}
