use std::collections::BTreeSet;

use crate::zone::known_zones;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CityEntry {
    pub zh: &'static str,
    pub en: &'static str,
    pub code: &'static str,
    pub time_zone: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    City,
    Zone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub zh: String,
    pub en: String,
    pub code: String,
    pub time_zone: String,
    pub kind: SearchKind,
}

pub const CITIES: &[CityEntry] = &[
    CityEntry { zh: "上海", en: "Shanghai", code: "SHA", time_zone: "Asia/Shanghai" },
    CityEntry { zh: "北京", en: "Beijing", code: "PEK", time_zone: "Asia/Shanghai" },
    CityEntry { zh: "深圳", en: "Shenzhen", code: "SZX", time_zone: "Asia/Shanghai" },
    CityEntry { zh: "广州", en: "Guangzhou", code: "CAN", time_zone: "Asia/Shanghai" },
    CityEntry { zh: "成都", en: "Chengdu", code: "CTU", time_zone: "Asia/Shanghai" },
    CityEntry { zh: "香港", en: "Hong Kong", code: "HKG", time_zone: "Asia/Hong_Kong" },
    CityEntry { zh: "澳门", en: "Macau", code: "MFM", time_zone: "Asia/Macau" },
    CityEntry { zh: "台北", en: "Taipei", code: "TPE", time_zone: "Asia/Taipei" },
    CityEntry { zh: "东京", en: "Tokyo", code: "TYO", time_zone: "Asia/Tokyo" },
    CityEntry { zh: "大阪", en: "Osaka", code: "OSA", time_zone: "Asia/Tokyo" },
    CityEntry { zh: "首尔", en: "Seoul", code: "SEL", time_zone: "Asia/Seoul" },
    CityEntry { zh: "乌兰巴托", en: "Ulaanbaatar", code: "ULN", time_zone: "Asia/Ulaanbaatar" },
    CityEntry { zh: "新加坡", en: "Singapore", code: "SIN", time_zone: "Asia/Singapore" },
    CityEntry { zh: "吉隆坡", en: "Kuala Lumpur", code: "KUL", time_zone: "Asia/Kuala_Lumpur" },
    CityEntry { zh: "曼谷", en: "Bangkok", code: "BKK", time_zone: "Asia/Bangkok" },
    CityEntry { zh: "河内", en: "Hanoi", code: "HAN", time_zone: "Asia/Bangkok" },
    CityEntry { zh: "胡志明市", en: "Ho Chi Minh City", code: "SGN", time_zone: "Asia/Ho_Chi_Minh" },
    CityEntry { zh: "雅加达", en: "Jakarta", code: "JKT", time_zone: "Asia/Jakarta" },
    CityEntry { zh: "马尼拉", en: "Manila", code: "MNL", time_zone: "Asia/Manila" },
    CityEntry { zh: "仰光", en: "Yangon", code: "RGN", time_zone: "Asia/Yangon" },
    CityEntry { zh: "达卡", en: "Dhaka", code: "DAC", time_zone: "Asia/Dhaka" },
    CityEntry { zh: "加德满都", en: "Kathmandu", code: "KTM", time_zone: "Asia/Kathmandu" },
    CityEntry { zh: "新德里", en: "New Delhi", code: "DEL", time_zone: "Asia/Kolkata" },
    CityEntry { zh: "孟买", en: "Mumbai", code: "BOM", time_zone: "Asia/Kolkata" },
    CityEntry { zh: "班加罗尔", en: "Bangalore", code: "BLR", time_zone: "Asia/Kolkata" },
    CityEntry { zh: "科伦坡", en: "Colombo", code: "CMB", time_zone: "Asia/Colombo" },
    CityEntry { zh: "卡拉奇", en: "Karachi", code: "KHI", time_zone: "Asia/Karachi" },
    CityEntry { zh: "塔什干", en: "Tashkent", code: "TAS", time_zone: "Asia/Tashkent" },
    CityEntry { zh: "阿拉木图", en: "Almaty", code: "ALA", time_zone: "Asia/Almaty" },
    CityEntry { zh: "喀布尔", en: "Kabul", code: "KBL", time_zone: "Asia/Kabul" },
    CityEntry { zh: "迪拜", en: "Dubai", code: "DXB", time_zone: "Asia/Dubai" },
    CityEntry { zh: "阿布扎比", en: "Abu Dhabi", code: "AUH", time_zone: "Asia/Dubai" },
    CityEntry { zh: "多哈", en: "Doha", code: "DOH", time_zone: "Asia/Qatar" },
    CityEntry { zh: "利雅得", en: "Riyadh", code: "RUH", time_zone: "Asia/Riyadh" },
    CityEntry { zh: "德黑兰", en: "Tehran", code: "THR", time_zone: "Asia/Tehran" },
    CityEntry { zh: "巴格达", en: "Baghdad", code: "BGW", time_zone: "Asia/Baghdad" },
    CityEntry { zh: "耶路撒冷", en: "Jerusalem", code: "JRS", time_zone: "Asia/Jerusalem" },
    CityEntry { zh: "特拉维夫", en: "Tel Aviv", code: "TLV", time_zone: "Asia/Jerusalem" },
    CityEntry { zh: "伊斯坦布尔", en: "Istanbul", code: "IST", time_zone: "Europe/Istanbul" },
    CityEntry { zh: "莫斯科", en: "Moscow", code: "MOW", time_zone: "Europe/Moscow" },
    CityEntry { zh: "基辅", en: "Kyiv", code: "IEV", time_zone: "Europe/Kiev" },
    CityEntry { zh: "雅典", en: "Athens", code: "ATH", time_zone: "Europe/Athens" },
    CityEntry { zh: "赫尔辛基", en: "Helsinki", code: "HEL", time_zone: "Europe/Helsinki" },
    CityEntry { zh: "华沙", en: "Warsaw", code: "WAW", time_zone: "Europe/Warsaw" },
    CityEntry { zh: "布拉格", en: "Prague", code: "PRG", time_zone: "Europe/Prague" },
    CityEntry { zh: "维也纳", en: "Vienna", code: "VIE", time_zone: "Europe/Vienna" },
    CityEntry { zh: "柏林", en: "Berlin", code: "BER", time_zone: "Europe/Berlin" },
    CityEntry { zh: "法兰克福", en: "Frankfurt", code: "FRA", time_zone: "Europe/Berlin" },
    CityEntry { zh: "慕尼黑", en: "Munich", code: "MUC", time_zone: "Europe/Berlin" },
    CityEntry { zh: "苏黎世", en: "Zurich", code: "ZRH", time_zone: "Europe/Zurich" },
    CityEntry { zh: "巴黎", en: "Paris", code: "PAR", time_zone: "Europe/Paris" },
    CityEntry { zh: "布鲁塞尔", en: "Brussels", code: "BRU", time_zone: "Europe/Brussels" },
    CityEntry { zh: "阿姆斯特丹", en: "Amsterdam", code: "AMS", time_zone: "Europe/Amsterdam" },
    CityEntry { zh: "哥本哈根", en: "Copenhagen", code: "CPH", time_zone: "Europe/Copenhagen" },
    CityEntry { zh: "斯德哥尔摩", en: "Stockholm", code: "STO", time_zone: "Europe/Stockholm" },
    CityEntry { zh: "奥斯陆", en: "Oslo", code: "OSL", time_zone: "Europe/Oslo" },
    CityEntry { zh: "罗马", en: "Rome", code: "ROM", time_zone: "Europe/Rome" },
    CityEntry { zh: "米兰", en: "Milan", code: "MIL", time_zone: "Europe/Rome" },
    CityEntry { zh: "马德里", en: "Madrid", code: "MAD", time_zone: "Europe/Madrid" },
    CityEntry { zh: "巴塞罗那", en: "Barcelona", code: "BCN", time_zone: "Europe/Madrid" },
    CityEntry { zh: "里斯本", en: "Lisbon", code: "LIS", time_zone: "Europe/Lisbon" },
    CityEntry { zh: "伦敦", en: "London", code: "LON", time_zone: "Europe/London" },
    CityEntry { zh: "都柏林", en: "Dublin", code: "DUB", time_zone: "Europe/Dublin" },
    CityEntry { zh: "雷克雅未克", en: "Reykjavik", code: "REK", time_zone: "Atlantic/Reykjavik" },
    CityEntry { zh: "开罗", en: "Cairo", code: "CAI", time_zone: "Africa/Cairo" },
    CityEntry { zh: "约翰内斯堡", en: "Johannesburg", code: "JNB", time_zone: "Africa/Johannesburg" },
    CityEntry { zh: "开普敦", en: "Cape Town", code: "CPT", time_zone: "Africa/Johannesburg" },
    CityEntry { zh: "内罗毕", en: "Nairobi", code: "NBO", time_zone: "Africa/Nairobi" },
    CityEntry { zh: "拉各斯", en: "Lagos", code: "LOS", time_zone: "Africa/Lagos" },
    CityEntry { zh: "卡萨布兰卡", en: "Casablanca", code: "CAS", time_zone: "Africa/Casablanca" },
    CityEntry { zh: "纽约", en: "New York", code: "NYC", time_zone: "America/New_York" },
    CityEntry { zh: "华盛顿", en: "Washington", code: "WAS", time_zone: "America/New_York" },
    CityEntry { zh: "波士顿", en: "Boston", code: "BOS", time_zone: "America/New_York" },
    CityEntry { zh: "多伦多", en: "Toronto", code: "YTO", time_zone: "America/Toronto" },
    CityEntry { zh: "芝加哥", en: "Chicago", code: "CHI", time_zone: "America/Chicago" },
    CityEntry { zh: "休斯敦", en: "Houston", code: "HOU", time_zone: "America/Chicago" },
    CityEntry { zh: "墨西哥城", en: "Mexico City", code: "MEX", time_zone: "America/Mexico_City" },
    CityEntry { zh: "丹佛", en: "Denver", code: "DEN", time_zone: "America/Denver" },
    CityEntry { zh: "凤凰城", en: "Phoenix", code: "PHX", time_zone: "America/Phoenix" },
    CityEntry { zh: "洛杉矶", en: "Los Angeles", code: "LAX", time_zone: "America/Los_Angeles" },
    CityEntry { zh: "旧金山", en: "San Francisco", code: "SFO", time_zone: "America/Los_Angeles" },
    CityEntry { zh: "西雅图", en: "Seattle", code: "SEA", time_zone: "America/Los_Angeles" },
    CityEntry { zh: "温哥华", en: "Vancouver", code: "YVR", time_zone: "America/Vancouver" },
    CityEntry { zh: "安克雷奇", en: "Anchorage", code: "ANC", time_zone: "America/Anchorage" },
    CityEntry { zh: "檀香山", en: "Honolulu", code: "HNL", time_zone: "Pacific/Honolulu" },
    CityEntry { zh: "圣保罗", en: "São Paulo", code: "SAO", time_zone: "America/Sao_Paulo" },
    CityEntry { zh: "里约热内卢", en: "Rio de Janeiro", code: "RIO", time_zone: "America/Sao_Paulo" },
    CityEntry { zh: "布宜诺斯艾利斯", en: "Buenos Aires", code: "BUE", time_zone: "America/Argentina/Buenos_Aires" },
    CityEntry { zh: "圣地亚哥", en: "Santiago", code: "SCL", time_zone: "America/Santiago" },
    CityEntry { zh: "利马", en: "Lima", code: "LIM", time_zone: "America/Lima" },
    CityEntry { zh: "波哥大", en: "Bogotá", code: "BOG", time_zone: "America/Bogota" },
    CityEntry { zh: "悉尼", en: "Sydney", code: "SYD", time_zone: "Australia/Sydney" },
    CityEntry { zh: "墨尔本", en: "Melbourne", code: "MEL", time_zone: "Australia/Melbourne" },
    CityEntry { zh: "布里斯班", en: "Brisbane", code: "BNE", time_zone: "Australia/Brisbane" },
    CityEntry { zh: "阿德莱德", en: "Adelaide", code: "ADL", time_zone: "Australia/Adelaide" },
    CityEntry { zh: "珀斯", en: "Perth", code: "PER", time_zone: "Australia/Perth" },
    CityEntry { zh: "奥克兰", en: "Auckland", code: "AKL", time_zone: "Pacific/Auckland" },
    CityEntry { zh: "协调世界时", en: "UTC", code: "UTC", time_zone: "UTC" },
];

pub fn find_city_by_zone(time_zone: &str) -> Option<CityEntry> {
    CITIES.iter().copied().find(|city| city.time_zone.eq_ignore_ascii_case(time_zone))
}

pub fn derive_names(time_zone: &str) -> (String, String, String) {
    if let Some(city) = find_city_by_zone(time_zone) {
        return (city.zh.to_owned(), city.en.to_owned(), city.code.to_owned());
    }
    let tail = time_zone.rsplit('/').next().unwrap_or(time_zone).replace('_', " ");
    let letters: String = tail
        .chars()
        .filter(char::is_ascii_alphabetic)
        .take(3)
        .collect::<String>()
        .to_ascii_uppercase();
    let code = if letters.is_empty() { "CLK".to_owned() } else { letters };
    (tail.clone(), tail, code)
}

fn strip_accent(ch: char) -> char {
    match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'š' | 'ş' => 's',
        'ť' | 'ţ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

pub fn fold(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ('\u{0300}'..='\u{036f}').contains(&ch) {
            continue;
        }
        if ch.is_whitespace() || matches!(ch, '_' | '/' | '-') {
            continue;
        }
        for lower in ch.to_lowercase() {
            out.push(strip_accent(lower));
        }
    }
    out
}

fn zone_entry(time_zone: &str) -> SearchResult {
    let (zh, en, code) = derive_names(time_zone);
    SearchResult {
        zh,
        en,
        code,
        time_zone: time_zone.to_owned(),
        kind: SearchKind::Zone,
    }
}

pub fn search_cities(query: &str, limit: usize) -> Vec<SearchResult> {
    let zones = known_zones();
    search_cities_with_zones(query, limit, &zones)
}

pub fn search_cities_with_zones(query: &str, limit: usize, zones: &[&str]) -> Vec<SearchResult> {
    let q = fold(query.trim());
    if q.is_empty() {
        return CITIES
            .iter()
            .take(limit)
            .map(|city| SearchResult {
                zh: city.zh.to_owned(),
                en: city.en.to_owned(),
                code: city.code.to_owned(),
                time_zone: city.time_zone.to_owned(),
                kind: SearchKind::City,
            })
            .collect();
    }
    let mut scored: Vec<(u8, SearchResult)> = Vec::new();
    for city in CITIES {
        let keys = [
            fold(city.zh),
            fold(city.en),
            city.code.to_ascii_lowercase(),
            fold(city.time_zone),
        ];
        let score = if keys.iter().any(|key| key.starts_with(&q)) {
            Some(0)
        } else if keys.iter().any(|key| key.contains(&q)) {
            Some(1)
        } else {
            None
        };
        if let Some(score) = score {
            scored.push((
                score,
                SearchResult {
                    zh: city.zh.to_owned(),
                    en: city.en.to_owned(),
                    code: city.code.to_owned(),
                    time_zone: city.time_zone.to_owned(),
                    kind: SearchKind::City,
                },
            ));
        }
    }
    let matched_zones: BTreeSet<String> = scored
        .iter()
        .map(|(_, item)| item.time_zone.to_ascii_lowercase())
        .collect();
    let mut seen_extra = BTreeSet::new();
    for &zone in zones {
        let lower = zone.to_ascii_lowercase();
        if matched_zones.contains(&lower)
            || find_city_by_zone(zone).is_some()
            || !seen_extra.insert(lower)
        {
            continue;
        }
        if fold(zone).contains(&q) {
            scored.push((2, zone_entry(zone)));
        }
    }
    scored.sort_by_key(|(score, _)| *score);
    scored.into_iter().take(limit).map(|(_, item)| item).collect()
}
