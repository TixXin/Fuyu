use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    App,
    ArtistFirst,
    Web,
    Browser,
}

use Kind::{App as APP, ArtistFirst as ARTIST_FIRST, Browser as BROWSER, Web as WEB};

#[derive(Debug, Clone, Copy)]
pub struct Known {
    pub needles: &'static [&'static str],
    pub names: [&'static str; 2],
    pub titles: &'static [&'static str],
    pub kind: Kind,
}

const fn known(needles: &'static [&'static str], names: [&'static str; 2], titles: &'static [&'static str], kind: Kind) -> Known {
    Known { needles, names, titles, kind }
}

pub const KNOWN: &[Known] = &[
    known(
        &["xtmusic", "fnmusic", "feiniumusic", "feiniu-music", "fnnas-music", "飞牛音乐"],
        ["飞牛音乐", "飞牛音乐"],
        &["飞牛音乐", "xtMusic", "FnMusic", "FeiNiuMusic", "飞牛私有云音乐"],
        WEB,
    ),
    known(&["streammusic", "stream-music", "音流"], ["音流", "Stream Music"], &["音流", "Stream Music", "StreamMusic"], APP),
    known(&["feishin"], ["Feishin", "Feishin"], &["Feishin"], WEB),
    known(&["supersonic"], ["Supersonic", "Supersonic"], &["Supersonic"], APP),
    known(&["sonixd"], ["Sonixd", "Sonixd"], &["Sonixd"], APP),
    known(&["aonsoku"], ["Aonsoku", "Aonsoku"], &["Aonsoku"], APP),
    known(&["navidrome"], ["Navidrome", "Navidrome"], &["Navidrome"], WEB),
    known(&["plexamp"], ["Plexamp", "Plexamp"], &["Plexamp"], APP),
    known(&["finamp"], ["Finamp", "Finamp"], &["Finamp"], APP),
    known(&["roon", "roonappliance"], ["Roon", "Roon"], &["Roon"], APP),
    known(&["audirvana"], ["Audirvana", "Audirvana"], &["Audirvana", "Audirvāna"], APP),
    known(
        &["163music", "cloudmusic", "neteasemusic", "netease-cloud-music"],
        ["网易云音乐", "NetEase Cloud Music"],
        &["网易云音乐", "NetEase Cloud Music", "CloudMusic"],
        WEB,
    ),
    known(&["yesplaymusic"], ["YesPlayMusic", "YesPlayMusic"], &["YesPlayMusic"], WEB),
    known(&["splayer"], ["SPlayer", "SPlayer"], &["SPlayer"], APP),
    known(&["lyricease"], ["LyricEase", "LyricEase"], &["LyricEase"], APP),
    known(&["algermusicplayer", "algermusic"], ["AlgerMusic", "AlgerMusic"], &["AlgerMusicPlayer", "AlgerMusic"], APP),
    known(&["qqmusic"], ["QQ音乐", "QQ Music"], &["QQ音乐", "QQ Music", "QQMusic"], WEB),
    known(&["kugou"], ["酷狗音乐", "KuGou Music"], &["酷狗音乐", "酷狗概念版", "KuGou"], APP),
    known(&["kuwo", "kwmusic"], ["酷我音乐", "Kuwo Music"], &["酷我音乐", "Kuwo"], APP),
    known(&["sodamusic", "qishui", "汽水音乐", "soda.music"], ["汽水音乐", "Soda Music"], &["汽水音乐", "Soda Music", "SodaMusic"], WEB),
    known(
        &["lx-music", "lxmusic", "洛雪音乐", "toside.music"],
        ["洛雪音乐", "LX Music"],
        &["洛雪音乐", "洛雪音乐助手", "LX Music", "lx-music-desktop"],
        APP,
    ),
    known(&["musicfree"], ["MusicFree", "MusicFree"], &["MusicFree"], APP),
    known(&["listen1", "listen 1"], ["Listen 1", "Listen 1"], &["Listen 1", "Listen1"], WEB),
    known(&["tongzhong", "铜钟"], ["铜钟", "Tongzhong"], &["铜钟", "Tongzhong"], WEB),
    known(&["ttplayer", "qianqian", "千千音乐", "千千静听"], ["千千音乐", "千千音乐"], &["千千音乐", "千千静听", "TTPlayer"], APP),
    known(&["migumusic", "咪咕音乐"], ["咪咕音乐", "Migu Music"], &["咪咕音乐", "Migu Music"], APP),
    known(&["bodian", "波点音乐"], ["波点音乐", "波点音乐"], &["波点音乐"], APP),
    known(&["saltplayer", "椒盐音乐"], ["椒盐音乐", "Salt Player"], &["椒盐音乐", "Salt Player", "SaltPlayer"], APP),
    known(&["fongermusic", "方格音乐"], ["方格音乐", "方格音乐"], &["方格音乐", "FongerMusic"], APP),
    known(&["hibymusic", "海贝音乐"], ["海贝音乐", "HiBy Music"], &["海贝音乐", "HiBy Music", "HiByMusic"], APP),
    known(&["cider"], ["Cider", "Cider"], &["Cider"], APP),
    known(&["spotify"], ["Spotify", "Spotify"], &["Spotify", "Spotify Free", "Spotify Premium"], APP),
    known(&["spotube"], ["Spotube", "Spotube"], &["Spotube"], APP),
    known(&["apple.music", "applemusic", "music.ui", "com.apple.music"], ["Apple Music", "Apple Music"], &["Apple Music"], APP),
    known(&["itunes", "com.apple.itunes"], ["iTunes", "iTunes"], &["iTunes"], APP),
    known(&["tidal"], ["TIDAL", "TIDAL"], &["TIDAL"], APP),
    known(&["deezer"], ["Deezer", "Deezer"], &["Deezer"], APP),
    known(&["qobuz"], ["Qobuz", "Qobuz"], &["Qobuz"], APP),
    known(&["amazonmusic", "amazon music", "amazon.music"], ["Amazon Music", "Amazon Music"], &["Amazon Music"], APP),
    known(
        &["youtube-music", "youtubemusic", "ytmdesktop", "youtube music", "app.ytmd"],
        ["YouTube Music", "YouTube Music"],
        &["YouTube Music"],
        WEB,
    ),
    known(&["nuclear"], ["Nuclear", "Nuclear"], &["Nuclear"], APP),
    known(&["foobar2000", "foobar"], ["foobar2000", "foobar2000"], &["foobar2000"], ARTIST_FIRST),
    known(&["musicbee"], ["MusicBee", "MusicBee"], &["MusicBee"], ARTIST_FIRST),
    known(&["aimp"], ["AIMP", "AIMP"], &["AIMP"], ARTIST_FIRST),
    known(&["winamp"], ["Winamp", "Winamp"], &["Winamp"], ARTIST_FIRST),
    known(&["wacup"], ["WACUP", "WACUP"], &["WACUP"], ARTIST_FIRST),
    known(&["dopamine"], ["Dopamine", "Dopamine"], &["Dopamine"], APP),
    known(&["harmonoid"], ["Harmonoid", "Harmonoid"], &["Harmonoid"], APP),
    known(&["tauonmb", "tauon"], ["Tauon", "Tauon"], &["Tauon Music Box", "Tauon"], APP),
    known(&["strawberry"], ["Strawberry", "Strawberry"], &["Strawberry"], ARTIST_FIRST),
    known(&["clementine"], ["Clementine", "Clementine"], &["Clementine"], ARTIST_FIRST),
    known(&["elisa"], ["Elisa", "Elisa"], &["Elisa"], APP),
    known(&["audacious"], ["Audacious", "Audacious"], &["Audacious"], ARTIST_FIRST),
    known(&["deadbeef"], ["DeaDBeeF", "DeaDBeeF"], &["DeaDBeeF"], ARTIST_FIRST),
    known(&["mediamonkey"], ["MediaMonkey", "MediaMonkey"], &["MediaMonkey"], ARTIST_FIRST),
    known(&["resonic"], ["Resonic", "Resonic"], &["Resonic"], APP),
    known(&["mcool"], ["Mcool", "Mcool"], &["Mcool"], APP),
    known(&["tuneblade"], ["TuneBlade", "TuneBlade"], &["TuneBlade"], APP),
    known(&["swinsian"], ["Swinsian", "Swinsian"], &["Swinsian"], APP),
    known(&["com.coppertino.vox", "vox"], ["VOX", "VOX"], &["VOX"], APP),
    known(&["org.cogx.cog", "cog"], ["Cog", "Cog"], &["Cog"], ARTIST_FIRST),
    known(&["pine player", "pineplayer"], ["Pine Player", "Pine Player"], &["Pine Player"], ARTIST_FIRST),
    known(&["doppler"], ["Doppler", "Doppler"], &["Doppler"], APP),
    known(&["com.colliderli.iina", "iina"], ["IINA", "IINA"], &["IINA"], APP),
    known(&["vlc"], ["VLC", "VLC"], &["VLC media player", "VLC"], APP),
    known(&["potplayer"], ["PotPlayer", "PotPlayer"], &["PotPlayer"], APP),
    known(&["mpv"], ["mpv", "mpv"], &["mpv"], APP),
    known(&["mpc-hc", "mpc-be"], ["MPC", "MPC"], &["Media Player Classic", "MPC-HC", "MPC-BE"], APP),
    known(&["kmplayer"], ["KMPlayer", "KMPlayer"], &["KMPlayer"], APP),
    known(&["wmplayer"], ["Windows Media Player", "Windows Media Player"], &["Windows Media Player"], APP),
    known(&["zunemusic", "zune", "groove"], ["Groove 音乐", "Groove Music"], &["Groove Music", "Groove"], APP),
    known(&["chrome"], ["Chrome", "Chrome"], &["Google Chrome", "Chrome"], BROWSER),
    known(&["msedge", "edge", "edgemac"], ["Edge", "Edge"], &["Microsoft Edge", "Microsoft\u{200b} Edge", "Edge"], BROWSER),
    known(&["firefox", "308046b0af4a39cb"], ["Firefox", "Firefox"], &["Mozilla Firefox", "Firefox"], BROWSER),
    known(&["brave"], ["Brave", "Brave"], &["Brave"], BROWSER),
    known(&["opera"], ["Opera", "Opera"], &["Opera"], BROWSER),
    known(&["vivaldi"], ["Vivaldi", "Vivaldi"], &["Vivaldi"], BROWSER),
    known(&["arc"], ["Arc", "Arc"], &["Arc"], BROWSER),
    known(&["safari"], ["Safari", "Safari"], &["Safari"], BROWSER),
];

const BROWSER_WORDS: &[&str] = &["chromium", "browser", "thebrowser"];
const GENERIC: &[&str] = &["app", "application", "main", "client", "desktop", "player", "music", "windows"];
const APPLE_MUSIC_ON_A_MAC: &[&str] = &["music", "音乐"];
const LOOSE_CHARS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Custom {
    pub id: String,
    pub name: String,
}

fn stem(id: &str) -> String {
    let base = file_name(id).to_ascii_lowercase();
    base.strip_suffix(".exe").or_else(|| base.strip_suffix(".app")).unwrap_or(&base).to_owned()
}

pub fn file_name(id: &str) -> &str {
    let id = id.trim().trim_matches('"');
    id.rsplit(['\\', '/']).next().unwrap_or(id).trim()
}

fn words(text: &str) -> Vec<&str> {
    text.split(|unit: char| unit.is_ascii() && !unit.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect()
}

fn holds(id: &[&str], needle: &str) -> bool {
    let needle = words(needle);
    let Some((last, before)) = needle.split_last() else { return false };
    let long = needle.iter().map(|word| word.chars().count()).sum::<usize>() >= LOOSE_CHARS;
    id.windows(needle.len()).any(|run| {
        let end = run[before.len()];
        run[..before.len()] == *before && (end == *last || (long && end.starts_with(last)))
    })
}

fn find(id: &str) -> Option<&'static Known> {
    let stem = stem(id);
    let id = words(&stem);
    KNOWN.iter().find(|known| known.needles.iter().any(|needle| holds(&id, needle)))
}

pub fn custom_id(raw: &str) -> Option<String> {
    let base = file_name(raw).to_ascii_lowercase();
    (!base.is_empty()).then_some(base)
}

fn is_custom(id: &str, custom: &Custom) -> bool {
    let mine = stem(&custom.id);
    !mine.is_empty() && stem(id) == mine
}

pub fn is_browser(id: &str) -> bool {
    let stem = stem(id);
    find(id).is_some_and(|known| known.kind == Kind::Browser) || words(&stem).iter().any(|word| BROWSER_WORDS.contains(word))
}

fn capital(text: &str) -> String {
    let mut units = text.chars();
    units.next().map(|first| first.to_ascii_uppercase().to_string() + units.as_str()).unwrap_or_default()
}

pub fn name(id: &str, custom: &[Custom], locale: &str) -> String {
    if let Some(found) = custom.iter().find(|custom| is_custom(id, custom)) {
        return found.name.clone();
    }
    if let Some(known) = find(id) {
        return known.names[usize::from(!locale.starts_with("zh"))].to_owned();
    }
    let file = file_name(id);
    if file.len() > 4 && file.to_ascii_lowercase().ends_with(".exe") {
        return capital(&file[..file.len() - 4]);
    }
    if file.contains(['!', '.'])
        && let Some(needle) = process_needle(file)
    {
        return capital(&needle);
    }
    file.to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    Own,
    Page(&'static Known),
}

impl PartialEq for Known {
    fn eq(&self, other: &Self) -> bool {
        self.needles == other.needles
    }
}

impl Eq for Known {}

pub fn recognize(program: &str, title: &str, custom: &[Custom]) -> Option<Match> {
    if custom.iter().any(|custom| is_custom(program, custom)) {
        return Some(Match::Own);
    }
    if !is_browser(program) && find(program).is_some_and(|known| known.kind != Kind::Browser) {
        return Some(Match::Own);
    }
    let title = crate::titles::without_browser(title.trim());
    let pages = KNOWN.iter().filter(|known| known.kind == Kind::Web);
    pages.into_iter().find(|known| crate::titles::mentions(title, known)).map(Match::Page)
}

pub fn artist_first(id: &str) -> bool {
    find(id).is_some_and(|known| known.kind == Kind::ArtistFirst)
}

pub fn is_apple_music(id: &str) -> bool {
    find(id).is_some_and(|known| known.names[1] == "Apple Music")
}

pub fn same_player(id: &str, program: &str) -> bool {
    let Some(known) = find(id) else { return false };
    let program_name = stem(program);
    let shown = known.names.iter().chain(known.titles).any(|name| name.eq_ignore_ascii_case(&program_name));
    let own = is_apple_music(id) && APPLE_MUSIC_ON_A_MAC.contains(&program_name.as_str());
    shown || own || find(program) == Some(known)
}

fn last_word(text: &str) -> Option<String> {
    let file = file_name(text).to_ascii_lowercase();
    let stem = file.strip_suffix(".exe").unwrap_or(&file);
    let name = stem.rsplit('.').next().unwrap_or(stem);
    let plain = name.chars().all(|unit| !unit.is_ascii() || unit.is_ascii_alphanumeric() || matches!(unit, '-' | '_' | ' '));
    (name.chars().count() >= 3 && plain && !GENERIC.contains(&name)).then(|| name.to_owned())
}

pub fn process_needle(id: &str) -> Option<String> {
    let Some((package, app)) = id.rsplit_once('!') else { return last_word(id) };
    last_word(app).or_else(|| last_word(package.split('_').next().unwrap_or(package)))
}

pub fn names_process(id: &str, program: &str) -> bool {
    let Some(needle) = process_needle(id) else { return false };
    let stem = stem(program);
    let long = |text: &str| text.chars().count() >= LOOSE_CHARS;
    stem == needle || (long(&stem) && needle.starts_with(&stem)) || (long(&needle) && stem.starts_with(&needle))
}
