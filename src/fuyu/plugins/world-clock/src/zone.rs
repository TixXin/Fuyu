use crate::civil::{DAY_MS, HOUR_MS, MINUTE_MS, civil_from_days, nth_weekday};

pub const MAX_ZONE_LEN: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DstRule {
    None,
    Us,
    Eu,
    Au,
    Nz,
    Il,
    Cl,
    Eg,
    Lh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZoneDef {
    std_offset_min: i32,
    rule: DstRule,
}

fn parse_etc_gmt(tz: &str) -> Option<ZoneDef> {
    let rest = tz
        .strip_prefix("Etc/GMT")
        .or_else(|| tz.strip_prefix("etc/gmt"))?;
    if rest.is_empty() {
        return Some(ZoneDef { std_offset_min: 0, rule: DstRule::None });
    }
    let sign = match rest.as_bytes().first()? {
        b'+' => -1,
        b'-' => 1,
        _ => return None,
    };
    let hours: i32 = rest[1..].parse().ok()?;
    let valid = if sign < 0 { (0..=12).contains(&hours) } else { (0..=14).contains(&hours) };
    valid.then_some(ZoneDef { std_offset_min: sign * hours * 60, rule: DstRule::None })
}

fn lookup(tz: &str) -> Option<ZoneDef> {
    if tz.is_empty() || tz.len() > MAX_ZONE_LEN {
        return None;
    }
    if let Some(etc) = parse_etc_gmt(tz) {
        return Some(etc);
    }
    for line in TABLE.lines() {
        let mut parts = line.split('|');
        let names = parts.next()?;
        if !names.split(',').any(|known| known.eq_ignore_ascii_case(tz)) {
            continue;
        }
        let offset = parts.next()?.parse::<i32>().ok()?;
        let rule = match parts.next().unwrap_or("") {
            "u" => DstRule::Us,
            "e" => DstRule::Eu,
            "a" => DstRule::Au,
            "z" => DstRule::Nz,
            "i" => DstRule::Il,
            "c" => DstRule::Cl,
            "g" => DstRule::Eg,
            "l" => DstRule::Lh,
            _ => DstRule::None,
        };
        return Some(ZoneDef { std_offset_min: offset, rule });
    }
    None
}

pub fn is_valid_time_zone(tz: &str) -> bool {
    lookup(tz.trim()).is_some()
}

pub fn canonical_zone(tz: &str) -> Option<&'static str> {
    let wanted = tz.trim();
    if wanted.is_empty() || wanted.len() > MAX_ZONE_LEN {
        return None;
    }
    for line in TABLE.lines() {
        let names = line.split('|').next()?;
        if let Some(found) = names.split(',').find(|known| known.eq_ignore_ascii_case(wanted)) {
            return Some(found);
        }
    }
    None
}

pub fn known_zones() -> Vec<&'static str> {
    let mut out = Vec::new();
    for line in TABLE.lines() {
        if let Some(names) = line.split('|').next() {
            for name in names.split(',') {
                if !name.is_empty() {
                    out.push(name);
                }
            }
        }
    }
    out
}

fn dst_bounds_utc(year: i32, std_offset_min: i32, rule: DstRule) -> Option<(i64, i64, i32)> {
    let std_ms = i64::from(std_offset_min) * MINUTE_MS;
    let dst60_ms = i64::from(std_offset_min + 60) * MINUTE_MS;
    match rule {
        DstRule::None => None,
        DstRule::Us => {
            let spring = nth_weekday(year, 3, 6, 2) * DAY_MS + 2 * HOUR_MS - std_ms;
            let autumn = nth_weekday(year, 11, 6, 1) * DAY_MS + 2 * HOUR_MS - dst60_ms;
            Some((spring, autumn, 60))
        }
        DstRule::Eu => {
            let spring = nth_weekday(year, 3, 6, -1) * DAY_MS + HOUR_MS;
            let autumn = nth_weekday(year, 10, 6, -1) * DAY_MS + HOUR_MS;
            Some((spring, autumn, 60))
        }
        DstRule::Au => {
            let spring = nth_weekday(year, 10, 6, 1) * DAY_MS + 2 * HOUR_MS - std_ms;
            let autumn = nth_weekday(year, 4, 6, 1) * DAY_MS + 3 * HOUR_MS - dst60_ms;
            Some((spring, autumn, 60))
        }
        DstRule::Nz => {
            let spring = nth_weekday(year, 9, 6, -1) * DAY_MS + 2 * HOUR_MS - std_ms;
            let autumn = nth_weekday(year, 4, 6, 1) * DAY_MS + 3 * HOUR_MS - dst60_ms;
            Some((spring, autumn, 60))
        }
        DstRule::Il => {
            let fri = nth_weekday(year, 3, 6, -1) - 2;
            let spring = fri * DAY_MS + 2 * HOUR_MS - std_ms;
            let autumn = nth_weekday(year, 10, 6, -1) * DAY_MS + 2 * HOUR_MS - dst60_ms;
            Some((spring, autumn, 60))
        }
        DstRule::Cl => {
            let spring = (nth_weekday(year, 9, 5, 1) + 1) * DAY_MS - std_ms;
            let autumn = (nth_weekday(year, 4, 5, 1) + 1) * DAY_MS - dst60_ms;
            Some((spring, autumn, 60))
        }
        DstRule::Eg => {
            let spring = nth_weekday(year, 4, 4, -1) * DAY_MS - std_ms;
            let autumn = (nth_weekday(year, 10, 3, -1) + 1) * DAY_MS - dst60_ms;
            Some((spring, autumn, 60))
        }
        DstRule::Lh => {
            let dst30_ms = i64::from(std_offset_min + 30) * MINUTE_MS;
            let spring = nth_weekday(year, 10, 6, 1) * DAY_MS + 2 * HOUR_MS - std_ms;
            let autumn = nth_weekday(year, 4, 6, 1) * DAY_MS + 2 * HOUR_MS - dst30_ms;
            Some((spring, autumn, 30))
        }
    }
}

pub fn offset_minutes_at_utc(tz: &str, utc_ms: i64) -> Option<i32> {
    let def = lookup(tz.trim())?;
    let std_local = utc_ms + i64::from(def.std_offset_min) * MINUTE_MS;
    let (year, _, _) = civil_from_days(std_local.div_euclid(DAY_MS));
    let Some((spring, autumn, delta)) = dst_bounds_utc(year, def.std_offset_min, def.rule) else {
        return Some(def.std_offset_min);
    };
    let active = if spring < autumn {
        utc_ms >= spring && utc_ms < autumn
    } else {
        utc_ms < autumn || utc_ms >= spring
    };
    Some(if active { def.std_offset_min + delta } else { def.std_offset_min })
}

const TABLE: &str = "\
UTC,Etc/UTC,GMT|0
Pacific/Niue,Pacific/Pago_Pago,Pacific/Midway|-660
America/Adak|-600|u
Pacific/Honolulu,Pacific/Tahiti,Pacific/Rarotonga|-600
Pacific/Marquesas|-570
America/Anchorage,America/Juneau,America/Nome|-540|u
Pacific/Gambier|-540
America/Los_Angeles,America/Vancouver,America/Tijuana|-480|u
Pacific/Pitcairn|-480
America/Denver,America/Edmonton,America/Boise|-420|u
America/Phoenix,America/Hermosillo,America/Whitehorse,America/Mazatlan|-420
America/Chicago,America/Winnipeg,America/Matamoros|-360|u
America/Mexico_City,America/Monterrey,America/Guatemala,America/Costa_Rica,America/Regina,America/El_Salvador,America/Managua,America/Tegucigalpa,Pacific/Galapagos|-360
Pacific/Easter|-360|c
America/New_York,America/Toronto,America/Detroit,America/Indiana/Indianapolis,America/Nassau,America/Havana,America/Port-au-Prince,America/Grand_Turk|-300|u
America/Bogota,America/Lima,America/Guayaquil,America/Panama,America/Jamaica,America/Cancun|-300
America/Halifax,America/Moncton,Atlantic/Bermuda|-240|u
America/Santiago|-240|c
America/Caracas,America/La_Paz,America/Manaus,America/Cuiaba,America/Santo_Domingo,America/Puerto_Rico,America/Barbados,America/Guyana,America/Port_of_Spain|-240
America/St_Johns|-210|u
America/Miquelon|-180|u
America/Sao_Paulo,America/Argentina/Buenos_Aires,America/Montevideo,America/Asuncion,America/Bahia,America/Fortaleza,America/Recife,America/Cayenne,America/Paramaribo,America/Punta_Arenas,America/Araguaina,Atlantic/Stanley|-180
America/Nuuk,America/Godthab|-120|e
Atlantic/South_Georgia|-120
Atlantic/Azores|-60|e
Atlantic/Cape_Verde|-60
Europe/London,Europe/Dublin,Europe/Lisbon,Atlantic/Canary,Atlantic/Faroe,Atlantic/Madeira|0|e
Atlantic/Reykjavik,Africa/Accra,Africa/Dakar,Africa/Abidjan,Africa/Bamako,Africa/Monrovia,Africa/Sao_Tome|0
Europe/Berlin,Europe/Paris,Europe/Rome,Europe/Madrid,Europe/Amsterdam,Europe/Brussels,Europe/Vienna,Europe/Zurich,Europe/Prague,Europe/Warsaw,Europe/Budapest,Europe/Stockholm,Europe/Oslo,Europe/Copenhagen,Europe/Luxembourg,Europe/Belgrade,Europe/Zagreb,Europe/Ljubljana,Europe/Bratislava,Europe/Malta,Europe/Busingen,Europe/Vaduz,Europe/Monaco,Europe/Andorra,Europe/Gibraltar|60|e
Africa/Lagos,Africa/Casablanca,Africa/Algiers,Africa/Tunis,Africa/Kinshasa,Africa/Luanda,Africa/Douala|60
Europe/Athens,Europe/Helsinki,Europe/Kiev,Europe/Kyiv,Europe/Bucharest,Europe/Sofia,Europe/Tallinn,Europe/Riga,Europe/Vilnius,Europe/Chisinau,Europe/Nicosia,Asia/Nicosia,Asia/Beirut|120|e
Asia/Jerusalem,Asia/Tel_Aviv,Asia/Hebron|120|i
Africa/Cairo|120|g
Africa/Johannesburg,Africa/Harare,Africa/Maputo,Africa/Lusaka,Africa/Tripoli,Africa/Khartoum,Africa/Juba,Africa/Windhoek,Europe/Kaliningrad|120
Europe/Istanbul,Europe/Moscow,Europe/Minsk,Europe/Volgograd,Asia/Riyadh,Asia/Baghdad,Asia/Qatar,Asia/Kuwait,Asia/Bahrain,Asia/Aden,Asia/Amman,Asia/Damascus,Africa/Nairobi,Africa/Addis_Ababa,Africa/Dar_es_Salaam,Africa/Kampala,Indian/Antananarivo|180
Asia/Tehran|210
Asia/Dubai,Asia/Muscat,Asia/Baku,Asia/Tbilisi,Asia/Yerevan,Europe/Samara,Europe/Astrakhan,Europe/Saratov,Indian/Mauritius,Indian/Reunion,Indian/Mahe|240
Asia/Kabul|270
Asia/Karachi,Asia/Tashkent,Asia/Almaty,Asia/Ashgabat,Asia/Dushanbe,Asia/Samarkand,Asia/Qyzylorda,Asia/Yekaterinburg,Indian/Maldives|300
Asia/Kolkata,Asia/Calcutta,Asia/Colombo|330
Asia/Kathmandu,Asia/Katmandu|345
Asia/Dhaka,Asia/Bishkek,Asia/Thimphu,Asia/Omsk,Indian/Chagos|360
Asia/Yangon,Asia/Rangoon,Indian/Cocos|390
Asia/Bangkok,Asia/Ho_Chi_Minh,Asia/Saigon,Asia/Jakarta,Asia/Phnom_Penh,Asia/Vientiane,Asia/Pontianak,Asia/Krasnoyarsk,Asia/Novosibirsk,Asia/Barnaul,Asia/Tomsk,Asia/Hovd,Indian/Christmas|420
Asia/Shanghai,Asia/Chongqing,Asia/Hong_Kong,Asia/Macau,Asia/Taipei,Asia/Singapore,Asia/Kuala_Lumpur,Asia/Manila,Asia/Ulaanbaatar,Asia/Brunei,Asia/Makassar,Asia/Irkutsk,Asia/Urumqi,Australia/Perth,PRC|480
Australia/Eucla|525
Asia/Tokyo,Asia/Seoul,Asia/Pyongyang,Asia/Jayapura,Asia/Dili,Asia/Yakutsk,Asia/Chita,Pacific/Palau|540
Australia/Adelaide,Australia/Broken_Hill|570|a
Australia/Darwin|570
Australia/Sydney,Australia/Melbourne,Australia/Hobart,Australia/Canberra|600|a
Australia/Brisbane,Australia/Lindeman,Asia/Vladivostok,Pacific/Port_Moresby,Pacific/Guam,Pacific/Saipan|600
Australia/Lord_Howe|630|l
Pacific/Norfolk|660|a
Pacific/Guadalcanal,Pacific/Noumea,Pacific/Efate,Pacific/Bougainville,Asia/Magadan,Asia/Sakhalin,Asia/Srednekolymsk|660
Pacific/Auckland|720|z
Pacific/Fiji,Pacific/Tarawa,Pacific/Majuro,Pacific/Funafuti,Pacific/Nauru,Asia/Kamchatka,Asia/Anadyr|720
Pacific/Chatham|765|z
Pacific/Tongatapu,Pacific/Apia,Pacific/Fakaofo|780
Pacific/Kiritimati|840";
