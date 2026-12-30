use super::*;

fn good(name: &str, icon: &str, title: Words, summary: Words, installed: Option<&str>) -> Good {
    Good {
        runtime: fuyu_api::PluginRuntime::Rust,
        id: format!("demo/{name}"),
        title,
        summary,
        notes: words("修了几处毛病", "Mends a few things"),
        icon: good_icon(icon),
        categories: Vec::new(),
        publisher: "TixXin".into(),
        official: true,
        version: "1.2.0".into(),
        size: 640_000,
        needs: Vec::new(),
        part_of: None,
        installed: installed.map(str::to_owned),
        can_update: installed.is_some_and(|version| version != "1.2.0"),
        moved: None,
        beta: false,
        has_beta: false,
        going: None,
        hitch: None,
    }
}

pub(super) fn shop() -> Shop {
    let tides = words("看今天几点涨潮，出门前心里有数", "See when the tide comes in today");
    let mut weather = good("weather", "cloud", words("天气", "Weather"), words("岛上看天气和下雨提醒", "Weather and rain on the island"), None);
    weather.runtime = fuyu_api::PluginRuntime::Node;
    let going = Good { going: Some(Going::Downloading(0.4)), ..good("music", "music", words("音乐", "Music"), words("正在放什么，能切歌", "What is playing, with controls"), None) };
    let stuck = Good { hitch: Some(Hitch::NotTrusted), ..good("search", "search", words("搜索", "Search"), words("找文件和程序", "Finds files and programs"), None) };
    let moved = Good { moved: Some(Moved::Signer), official: false, publisher: "ann".into(), ..good("tides", "globe", words("赶海", "Shoreline"), tides, Some("1.0.0")) };
    let timer = good("timer", "timer", words("计时器", "Timer"), words("番茄钟和倒计时", "Pomodoro and countdowns"), Some("1.1.0"));
    let goose = Good {
        part_of: Some("demo/agents".into()),
        official: false,
        publisher: "ann".into(),
        ..good("agent-goose", "bot", words("Goose", "Goose"), words("把 Goose 的会话接进来", "Brings in the sessions of Goose"), None)
    };
    let notes = good("notes", "file-text", words("便签", "Notes"), words("随手记", "Jot things down"), Some("1.2.0"));
    Shop {
        stock: Stock::Ready,
        goods: vec![weather, going, stuck, moved, timer, notes, goose],
        by_itself: true,
        is_checking: false,
        checked: None,
        hitch: None,
    }
}
