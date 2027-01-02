use app_kit::{
    Lang, Size, Tone,
    stack::{Fill, Stack},
    text::Text,
};
use fuyu_api::{PluginRuntime, Point};
use gpui::{AnyElement, IntoElement, ParentElement, SharedString};

use crate::{Word, row::say};

fn ability(service: &str) -> Option<Word> {
    let name = service.split('/').next().unwrap_or(service);
    Some(match name {
        "timer" | "own-settings" | "services" | "crypto" | "charset" | "text" | "image" | "appearance" | "island" | "db" | "blob" | "legacy" | "os-permission" | "drag" => return None,
        "clipboard" | "paste" => Word::CanClipboard,
        "clipboard-history" => Word::CanClipboardHistory,
        "net" | "sockets" | "tcp" | "tls" | "relay" => Word::CanNet,
        "lan" | "http-server" => Word::CanServe,
        "ipc" => Word::CanIpc,
        "notify" | "notifications" => Word::CanNotify,
        "fs" | "archive" | "scan" | "volumes" | "file-shelf" => Word::CanFiles,
        "dialog" => Word::CanPickFiles,
        "process" | "terminals" => Word::CanRun,
        "screen" | "screen-pick" | "screen-record" | "screenshots" | "ocr" | "pin-window" => Word::CanScreen,
        "keyboard" => Word::CanType,
        "hotkey" => Word::CanHotkey,
        "pointer-monitor" => Word::CanPointer,
        "selection" => Word::CanSelection,
        "accessibility" => Word::CanControl,
        "windows" | "apps" => Word::CanWindows,
        "secrets" => Word::CanSecrets,
        "audio" | "media" | "media-session" => Word::CanSound,
        "audio-record" => Word::CanMicrophone,
        "power" | "keep-awake" => Word::CanStayAwake,
        "sysinfo" | "device" => Word::CanDevice,
        "shell-integration" | "links" => Word::CanOpen,
        "ai" | "ask" => Word::CanAi,
        "agents" | "agents.approvals" | "agents.control" | "agents.harness" | "agents.transcript" | "agent-usage" => Word::CanAgents,
        "notes" | "todos" | "calendar" | "messages" | "snippets" => Word::CanRecords,
        _ => Word::CanOthers,
    })
}

pub(super) fn partner_name(contract: &str, partner: Option<SharedString>, lang: Lang) -> Option<SharedString> {
    if partner.is_some() {
        return partner;
    }
    let name = match contract.split('/').next().unwrap_or(contract) {
        "agent-usage" => ("AI 用量", "AI usage"),
        "agents" | "agents.approvals" | "agents.control" | "agents.harness" | "agents.transcript" => ("AI 代理", "AI agents"),
        "ai" => ("AI 服务", "AI services"),
        "ask" => ("AI 问答", "Ask AI"),
        "calendar" | "calendar.source" => ("日历", "Calendar"),
        "clipboard-history" => ("剪贴板历史", "Clipboard history"),
        "file-shelf" => ("文件暂存", "File shelf"),
        "holidays" => ("节假日", "Holidays"),
        "keep-awake" => ("防睡眠", "Keep awake"),
        "lyrics" | "lyrics.source" => ("歌词", "Lyrics"),
        "media" => ("媒体播放", "Media playback"),
        "messages" => ("消息", "Messages"),
        "notes" => ("笔记", "Notes"),
        "pins" => ("贴图", "Pinned pictures"),
        "screenshot.actions" | "screenshots" => ("截图", "Screenshots"),
        "search" | "search.source" => ("搜索", "Search"),
        "snippets" => ("短语", "Snippets"),
        "sync.data" => ("跨设备同步", "Cross-device sync"),
        "terminals" => ("终端", "Terminals"),
        "todos" => ("待办", "To-dos"),
        "translation" | "translator" | "translator.engines" => ("翻译", "Translation"),
        _ => return None,
    };
    Some(say(name, lang))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partner_is_told_by_a_name_people_know_or_not_at_all() {
        let named = |contract, lang| partner_name(contract, None, lang).map(|name| name.to_string());
        assert_eq!(named("holidays/v1", Lang::Zh).as_deref(), Some("节假日"));
        assert_eq!(named("holidays/v1", Lang::En).as_deref(), Some("Holidays"));
        assert_eq!(named("made.up/v1", Lang::Zh), None);
        assert_eq!(partner_name("made.up/v1", Some("Calendar".into()), Lang::En).as_deref(), Some("Calendar"));
        assert_eq!(ability("audio-record/v1").map(|w| w.text(Lang::Zh)), Some("录制麦克风声音"));
        assert_eq!(ability("audio-record/v1").map(|w| w.text(Lang::En)), Some("Record from the microphone"));
        assert_eq!(ability("screen-record/v1").map(|w| w.text(Lang::Zh)), Some("截取和读取屏幕内容"));
        assert_eq!(ability("screen-record/v1").map(|w| w.text(Lang::En)), Some("Capture and read the screen"));
        assert_eq!(ability("ipc/v1").map(|w| w.text(Lang::Zh)), Some("和这台电脑上的其他程序通信"));
        assert_eq!(ability("ipc/v1").map(|w| w.text(Lang::En)), Some("Talk to other programs on this computer"));
        assert_eq!(ability("@someone/custom/v1").map(|w| w.text(Lang::Zh)), Some("和别的插件打交道"));
        assert_eq!(ability("@someone/custom/v1").map(|w| w.text(Lang::En)), Some("Work with other plugins"));
    }
}
