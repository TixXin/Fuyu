use crate::days::{DAY_MS, MINUTE_MS, civil_from_days, days_from_civil, days_in_month, iso_weekday};

pub const DEFAULT_LATITUDE: f64 = 31.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneRule {
    Fixed(i32),
    Eu { std_min: i32, dst_min: i32 },
    NorthAmerica { std_min: i32, dst_min: i32 },
    AustraliaSe,
    NewZealand,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct City {
    pub id: &'static str,
    pub text_key: &'static str,
    pub zone: &'static str,
    pub lat: f64,
    pub lon: f64,
    pub rule: ZoneRule,
}

pub const CITIES: [City; 35] = [
    City { id: "beijing", text_key: "city.beijing", zone: "Asia/Shanghai", lat: 39.9, lon: 116.4, rule: ZoneRule::Fixed(480) },
    City { id: "shanghai", text_key: "city.shanghai", zone: "Asia/Shanghai", lat: 31.23, lon: 121.47, rule: ZoneRule::Fixed(480) },
    City { id: "guangzhou", text_key: "city.guangzhou", zone: "Asia/Shanghai", lat: 23.13, lon: 113.26, rule: ZoneRule::Fixed(480) },
    City { id: "shenzhen", text_key: "city.shenzhen", zone: "Asia/Shanghai", lat: 22.54, lon: 114.06, rule: ZoneRule::Fixed(480) },
    City { id: "hangzhou", text_key: "city.hangzhou", zone: "Asia/Shanghai", lat: 30.27, lon: 120.16, rule: ZoneRule::Fixed(480) },
    City { id: "nanjing", text_key: "city.nanjing", zone: "Asia/Shanghai", lat: 32.06, lon: 118.8, rule: ZoneRule::Fixed(480) },
    City { id: "wuhan", text_key: "city.wuhan", zone: "Asia/Shanghai", lat: 30.59, lon: 114.31, rule: ZoneRule::Fixed(480) },
    City { id: "chengdu", text_key: "city.chengdu", zone: "Asia/Shanghai", lat: 30.57, lon: 104.07, rule: ZoneRule::Fixed(480) },
    City { id: "chongqing", text_key: "city.chongqing", zone: "Asia/Shanghai", lat: 29.56, lon: 106.55, rule: ZoneRule::Fixed(480) },
    City { id: "xian", text_key: "city.xian", zone: "Asia/Shanghai", lat: 34.34, lon: 108.94, rule: ZoneRule::Fixed(480) },
    City { id: "harbin", text_key: "city.harbin", zone: "Asia/Shanghai", lat: 45.8, lon: 126.53, rule: ZoneRule::Fixed(480) },
    City { id: "kunming", text_key: "city.kunming", zone: "Asia/Shanghai", lat: 25.04, lon: 102.71, rule: ZoneRule::Fixed(480) },
    City { id: "urumqi", text_key: "city.urumqi", zone: "Asia/Shanghai", lat: 43.83, lon: 87.62, rule: ZoneRule::Fixed(480) },
    City { id: "hongKong", text_key: "city.hongKong", zone: "Asia/Hong_Kong", lat: 22.32, lon: 114.17, rule: ZoneRule::Fixed(480) },
    City { id: "taipei", text_key: "city.taipei", zone: "Asia/Taipei", lat: 25.03, lon: 121.57, rule: ZoneRule::Fixed(480) },
    City { id: "tokyo", text_key: "city.tokyo", zone: "Asia/Tokyo", lat: 35.68, lon: 139.69, rule: ZoneRule::Fixed(540) },
    City { id: "seoul", text_key: "city.seoul", zone: "Asia/Seoul", lat: 37.57, lon: 126.98, rule: ZoneRule::Fixed(540) },
    City { id: "singapore", text_key: "city.singapore", zone: "Asia/Singapore", lat: 1.35, lon: 103.82, rule: ZoneRule::Fixed(480) },
    City { id: "bangkok", text_key: "city.bangkok", zone: "Asia/Bangkok", lat: 13.76, lon: 100.5, rule: ZoneRule::Fixed(420) },
    City { id: "delhi", text_key: "city.delhi", zone: "Asia/Kolkata", lat: 28.61, lon: 77.21, rule: ZoneRule::Fixed(330) },
    City { id: "dubai", text_key: "city.dubai", zone: "Asia/Dubai", lat: 25.2, lon: 55.27, rule: ZoneRule::Fixed(240) },
    City { id: "moscow", text_key: "city.moscow", zone: "Europe/Moscow", lat: 55.76, lon: 37.62, rule: ZoneRule::Fixed(180) },
    City { id: "istanbul", text_key: "city.istanbul", zone: "Europe/Istanbul", lat: 41.01, lon: 28.98, rule: ZoneRule::Fixed(180) },
    City { id: "berlin", text_key: "city.berlin", zone: "Europe/Berlin", lat: 52.52, lon: 13.4, rule: ZoneRule::Eu { std_min: 60, dst_min: 120 } },
    City { id: "paris", text_key: "city.paris", zone: "Europe/Paris", lat: 48.86, lon: 2.35, rule: ZoneRule::Eu { std_min: 60, dst_min: 120 } },
    City { id: "london", text_key: "city.london", zone: "Europe/London", lat: 51.51, lon: -0.13, rule: ZoneRule::Eu { std_min: 0, dst_min: 60 } },
    City { id: "newYork", text_key: "city.newYork", zone: "America/New_York", lat: 40.71, lon: -74.01, rule: ZoneRule::NorthAmerica { std_min: -300, dst_min: -240 } },
    City { id: "toronto", text_key: "city.toronto", zone: "America/Toronto", lat: 43.65, lon: -79.38, rule: ZoneRule::NorthAmerica { std_min: -300, dst_min: -240 } },
    City { id: "chicago", text_key: "city.chicago", zone: "America/Chicago", lat: 41.88, lon: -87.63, rule: ZoneRule::NorthAmerica { std_min: -360, dst_min: -300 } },
    City { id: "losAngeles", text_key: "city.losAngeles", zone: "America/Los_Angeles", lat: 34.05, lon: -118.24, rule: ZoneRule::NorthAmerica { std_min: -480, dst_min: -420 } },
    City { id: "vancouver", text_key: "city.vancouver", zone: "America/Vancouver", lat: 49.28, lon: -123.12, rule: ZoneRule::NorthAmerica { std_min: -480, dst_min: -420 } },
    City { id: "saoPaulo", text_key: "city.saoPaulo", zone: "America/Sao_Paulo", lat: -23.55, lon: -46.63, rule: ZoneRule::Fixed(-180) },
    City { id: "sydney", text_key: "city.sydney", zone: "Australia/Sydney", lat: -33.87, lon: 151.21, rule: ZoneRule::AustraliaSe },
    City { id: "melbourne", text_key: "city.melbourne", zone: "Australia/Melbourne", lat: -37.81, lon: 144.96, rule: ZoneRule::AustraliaSe },
    City { id: "auckland", text_key: "city.auckland", zone: "Pacific/Auckland", lat: -36.85, lon: 174.76, rule: ZoneRule::NewZealand },
];

pub fn find_city(id: &str) -> Option<&'static City> {
    CITIES.iter().find(|city| city.id == id)
}

pub fn is_city_id(id: &str) -> bool {
    find_city(id).is_some()
}

pub fn city_for_zone(zone: &str) -> Option<&'static City> {
    let id = match zone {
        "Asia/Shanghai" | "PRC" => Some("shanghai"),
        "Asia/Chongqing" | "Asia/Chungking" => Some("chongqing"),
        "Asia/Harbin" => Some("harbin"),
        "Asia/Urumqi" | "Asia/Kashgar" => Some("urumqi"),
        "Asia/Macau" => Some("hongKong"),
        "Asia/Calcutta" => Some("delhi"),
        "US/Eastern" => Some("newYork"),
        "US/Pacific" => Some("losAngeles"),
        "US/Central" => Some("chicago"),
        "Japan" => Some("tokyo"),
        _ => None,
    };
    if let Some(id) = id {
        return find_city(id);
    }
    CITIES.iter().find(|city| city.zone == zone)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunPlace {
    pub city: Option<&'static City>,
    pub latitude: f64,
    pub longitude: Option<f64>,
}

pub fn sun_place(chosen: Option<&str>, system_zone: Option<&str>) -> SunPlace {
    let city = chosen
        .and_then(find_city)
        .or_else(|| system_zone.and_then(city_for_zone));
    match city {
        Some(city) => SunPlace {
            city: Some(city),
            latitude: city.lat,
            longitude: Some(city.lon),
        },
        None => SunPlace {
            city: None,
            latitude: DEFAULT_LATITUDE,
            longitude: None,
        },
    }
}

fn nth_sunday(year: i32, month: u8, nth: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    let wait = (7 - iso_weekday(first)) % 7;
    first + i64::from(wait) + (nth - 1) * 7
}

fn last_sunday(year: i32, month: u8) -> i64 {
    let last = days_from_civil(year, month, days_in_month(year, month));
    let weekday = iso_weekday(last);
    let back = if weekday == 7 { 0 } else { weekday };
    last - i64::from(back)
}

pub fn rule_offset_minutes(rule: ZoneRule, utc_ms: i64) -> i32 {
    let utc_min = utc_ms.div_euclid(MINUTE_MS);
    let (year, _, _) = civil_from_days(utc_ms.div_euclid(DAY_MS));
    match rule {
        ZoneRule::Fixed(offset) => offset,
        ZoneRule::Eu { std_min, dst_min } => {
            let start = last_sunday(year, 3) * 1440 + 60;
            let end = last_sunday(year, 10) * 1440 + 60;
            if utc_min >= start && utc_min < end {
                dst_min
            } else {
                std_min
            }
        }
        ZoneRule::NorthAmerica { std_min, dst_min } => {
            let start = nth_sunday(year, 3, 2) * 1440 + 120 - i64::from(std_min);
            let end = nth_sunday(year, 11, 1) * 1440 + 120 - i64::from(dst_min);
            if utc_min >= start && utc_min < end {
                dst_min
            } else {
                std_min
            }
        }
        ZoneRule::AustraliaSe => {
            let end = nth_sunday(year, 4, 1) * 1440 + 180 - 660;
            let start = nth_sunday(year, 10, 1) * 1440 + 120 - 600;
            if utc_min < end || utc_min >= start {
                660
            } else {
                600
            }
        }
        ZoneRule::NewZealand => {
            let end = nth_sunday(year, 4, 1) * 1440 + 180 - 780;
            let start = last_sunday(year, 9) * 1440 + 120 - 720;
            if utc_min < end || utc_min >= start {
                780
            } else {
                720
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZonedClock {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub minute: u32,
    pub offset: i32,
}

pub fn zoned_clock(utc_ms: i64, city: Option<&City>, system_offset_min: i32) -> ZonedClock {
    let offset = city.map_or(system_offset_min, |one| rule_offset_minutes(one.rule, utc_ms));
    let local_ms = utc_ms + i64::from(offset) * MINUTE_MS;
    let days = local_ms.div_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    let minute = ((local_ms.rem_euclid(DAY_MS)) / MINUTE_MS) as u32;
    ZonedClock {
        year,
        month,
        day,
        minute,
        offset,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunDay {
    pub rise: f64,
    pub set: f64,
}

pub fn sun_day(clock: ZonedClock, latitude: f64, longitude: Option<f64>) -> SunDay {
    let rad = std::f64::consts::PI / 180.0;
    let lon = longitude.unwrap_or((f64::from(clock.offset) / 60.0) * 15.0);
    let day = (days_from_civil(clock.year, clock.month, clock.day)
        - days_from_civil(clock.year, 1, 1)
        + 1) as f64;
    let declination = 23.44 * ((2.0 * std::f64::consts::PI / 365.0) * (day - 81.0)).sin();
    let angle = (2.0 * std::f64::consts::PI * (day - 81.0)) / 364.0;
    let equation = 9.87 * (2.0 * angle).sin() - 7.53 * angle.cos() - 1.5 * angle.sin();
    let noon = 720.0 - 4.0 * lon - equation + f64::from(clock.offset);
    let cos_hour = ((-0.833 * rad).sin() - (latitude * rad).sin() * (declination * rad).sin())
        / ((latitude * rad).cos() * (declination * rad).cos());
    let hour = cos_hour.clamp(-1.0, 1.0).acos() / rad;
    SunDay {
        rise: noon - hour * 4.0,
        set: noon + hour * 4.0,
    }
}

pub fn minutes_text(minutes: f64) -> String {
    let whole = (minutes.round() as i64).rem_euclid(1440);
    format!("{:02}:{:02}", whole / 60, whole % 60)
}
