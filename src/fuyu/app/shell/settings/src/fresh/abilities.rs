use app_kit::{
    Lang, Size, Tone,
    stack::{Fill, Stack},
    text::Text,
};
use fuyu_api::{PluginRuntime, Point};
use gpui::{AnyElement, IntoElement, ParentElement};

use crate::Word;

fn ability(service: &str) -> Option<Word> {
    let name = service.split('/').next().unwrap_or(service);
    Some(match name {
        "timer" | "own-settings" | "services" | "crypto" | "charset" | "text" | "image" | "appearance" | "island" | "db" | "blob" | "legacy" | "os-permission" | "drag" => return None,
        "clipboard" | "paste" => Word::CanClipboard,
        "clipboard-history" => Word::CanClipboardHistory,
        "net" | "sockets" | "tcp" | "tls" | "relay" => Word::CanNet,
        "lan" | "http-server" => Word::CanServe,
        "notify" | "notifications" => Word::CanNotify,
        "fs" | "archive" | "scan" | "volumes" | "file-shelf" => Word::CanFiles,
        "dialog" => Word::CanPickFiles,
        "process" | "terminals" => Word::CanRun,
        "screen" | "screen-pick" | "screenshots" | "ocr" | "pin-window" => Word::CanScreen,
        "keyboard" => Word::CanType,
        "hotkey" => Word::CanHotkey,
        "pointer-monitor" => Word::CanPointer,
        "selection" => Word::CanSelection,
        "accessibility" => Word::CanControl,
        "windows" | "apps" => Word::CanWindows,
        "secrets" => Word::CanSecrets,
        "audio" | "media" | "media-session" => Word::CanSound,
        "power" | "keep-awake" => Word::CanStayAwake,
        "sysinfo" | "device" => Word::CanDevice,
        "shell-integration" | "links" => Word::CanOpen,
        "ai" | "ask" => Word::CanAi,
        "agents" | "agents.approvals" | "agents.control" | "agents.harness" | "agents.transcript" | "agent-usage" => Word::CanAgents,
        "notes" | "todos" | "calendar" | "messages" | "snippets" => Word::CanRecords,
        _ => Word::CanOthers,
    })
}

pub(super) fn listed<'a>(needs: impl IntoIterator<Item = &'a str>, runtime: PluginRuntime, lang: Lang) -> Option<AnyElement> {
    let mut words: Vec<Word> = Vec::new();
    for need in needs {
        if Point::ALL.iter().any(|point| point.name() == need) {
            continue;
        }
        if let Some(word) = ability(need)
            && !words.iter().any(|told| told.text(lang) == word.text(lang))
        {
            words.push(word);
        }
    }
    if runtime == PluginRuntime::Node {
        words.insert(0, Word::CanComputer);
    }
    if words.is_empty() {
        return None;
    }
    let lines = words.into_iter().map(|word| {
        let tone = if matches!(word, Word::CanComputer) { Tone::Warn } else { Tone::Dim };
        Text::plain(word.text(lang), word.shared(lang)).size(Size::S).paint(tone).lines(2)
    });
    Some(Stack::new("abilities").gap(Size::Xs).fill(Fill::Sunken).padded(Size::L).children(lines).into_any_element())
}
