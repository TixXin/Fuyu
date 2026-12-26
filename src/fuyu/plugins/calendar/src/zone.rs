use crate::civil::{DAY_MS, HOUR_MS, MINUTE_MS, civil_from_days, day_of, days_from_civil, month_len, nth_weekday};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yearly {
    Weekday { month: u32, ordinal: i64, weekday: u32 },
    Date { month: u32, day: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observance {
    pub start: i64,
    pub from: i32,
    pub to: i32,
    pub yearly: Option<Yearly>,
    pub until: Option<i64>,
    pub dates: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Zone {
    Fixed(i32),
    Rules(Vec<Observance>),
}

impl Observance {
    fn onsets(&self, around: i64, out: &mut Vec<i64>) {
        let year = civil_from_days(day_of(around)).0;
        match self.yearly {
            None => {
                out.push(self.start);
                out.extend(self.dates.iter().copied());
            }
            Some(yearly) => {
                for year in (year - 1)..=(year + 1) {
                    let day = match yearly {
                        Yearly::Weekday { month, ordinal, weekday } => {
                            let first = days_from_civil(year, month, 1);
                            nth_weekday(first, i64::from(month_len(year, month)), weekday, ordinal)
                        }
                        Yearly::Date { month, day } => Some(days_from_civil(year, month, day.min(month_len(year, month)))),
                    };
                    let Some(day) = day else { continue };
                    let onset = day * DAY_MS + self.start.rem_euclid(DAY_MS);
                    if onset >= self.start && self.until.is_none_or(|until| onset <= until) {
                        out.push(onset);
                    }
                }
                let last = self.until.filter(|until| day_of(*until) < days_from_civil(year - 1, 1, 1));
                out.push(last.unwrap_or(self.start));
            }
        }
    }
}

impl Zone {
    fn offset_by(&self, at: i64, threshold: impl Fn(i64, &Observance) -> i64) -> i32 {
        match self {
            Zone::Fixed(minutes) => *minutes,
            Zone::Rules(observances) => {
                let mut best: Option<(i64, i32)> = None;
                let mut onsets = Vec::new();
                for observance in observances {
                    onsets.clear();
                    observance.onsets(at, &mut onsets);
                    for onset in &onsets {
                        if threshold(*onset, observance) <= at && best.is_none_or(|(latest, _)| *onset > latest) {
                            best = Some((*onset, observance.to));
                        }
                    }
                }
                best.map(|(_, offset)| offset).unwrap_or_else(|| {
                    observances.iter().min_by_key(|observance| observance.start).map_or(0, |first| first.from)
                })
            }
        }
    }

    pub fn offset_at_local(&self, local: i64) -> i32 {
        self.offset_by(local, |onset, observance| onset + i64::from((observance.to - observance.from).max(0)) * MINUTE_MS)
    }

    pub fn to_utc(&self, local: i64) -> i64 {
        local - i64::from(self.offset_at_local(local)) * MINUTE_MS
    }

    pub fn to_local(&self, utc: i64) -> i64 {
        let offset = self.offset_by(utc, |onset, observance| onset - i64::from(observance.from) * MINUTE_MS);
        utc + i64::from(offset) * MINUTE_MS
    }
}

fn seasonal(standard: i32, spring: (Yearly, i64), autumn: (Yearly, i64)) -> Zone {
    let observance = |(yearly, time): (Yearly, i64), from, to| Observance {
        start: time,
        from,
        to,
        yearly: Some(yearly),
        until: None,
        dates: Vec::new(),
    };
    Zone::Rules(vec![observance(spring, standard, standard + 60), observance(autumn, standard + 60, standard)])
}

fn sunday(month: u32, ordinal: i64) -> Yearly {
    Yearly::Weekday { month, ordinal, weekday: 6 }
}

pub fn built_in(name: &str) -> Option<Zone> {
    let wanted = name.trim();
    let (offset, rule) = TABLE.lines().find_map(|line| {
        let mut parts = line.split('|');
        let names = parts.next()?;
        names.split(',').any(|known| known.eq_ignore_ascii_case(wanted)).then_some(())?;
        Some((parts.next()?.parse::<i32>().ok()?, parts.next().unwrap_or("")))
    })?;
    let eu = |hour: i64| (i64::from(offset) + hour) * MINUTE_MS + HOUR_MS;
    Some(match rule {
        "u" => seasonal(offset, (sunday(3, 2), 2 * HOUR_MS), (sunday(11, 1), 2 * HOUR_MS)),
        "e" => seasonal(offset, (sunday(3, -1), eu(0)), (sunday(10, -1), eu(60))),
        "a" => seasonal(offset, (sunday(10, 1), 2 * HOUR_MS), (sunday(4, 1), 3 * HOUR_MS)),
        "z" => seasonal(offset, (sunday(9, -1), 2 * HOUR_MS), (sunday(4, 1), 3 * HOUR_MS)),
        _ => Zone::Fixed(offset),
    })
}

const TABLE: &str = "\
UTC,Etc/UTC,Etc/GMT,GMT|0
Dateline Standard Time|-720
UTC-11|-660
Aleutian Standard Time,America/Adak|-600|u
Hawaiian Standard Time,Pacific/Honolulu|-600
Marquesas Standard Time,Pacific/Marquesas|-570
Alaskan Standard Time,America/Anchorage|-540|u
UTC-09|-540
Pacific Standard Time (Mexico),America/Tijuana|-480|u
UTC-08|-480
Pacific Standard Time,America/Los_Angeles,America/Vancouver|-480|u
US Mountain Standard Time,America/Phoenix|-420
Mountain Standard Time (Mexico),America/Mazatlan|-420
Mountain Standard Time,America/Denver,America/Edmonton|-420|u
Yukon Standard Time,America/Whitehorse|-420
Central America Standard Time,America/Guatemala,America/Costa_Rica|-360
Central Standard Time,America/Chicago,America/Winnipeg|-360|u
Easter Island Standard Time,Pacific/Easter|-360
Central Standard Time (Mexico),America/Mexico_City|-360
Canada Central Standard Time,America/Regina|-360
SA Pacific Standard Time,America/Bogota,America/Lima|-300
Eastern Standard Time (Mexico),America/Cancun|-300
Eastern Standard Time,America/New_York,America/Toronto,America/Montreal|-300|u
Haiti Standard Time,America/Port-au-Prince|-300|u
Cuba Standard Time,America/Havana|-300|u
US Eastern Standard Time,America/Indiana/Indianapolis|-300|u
Turks And Caicos Standard Time,America/Grand_Turk|-300|u
Paraguay Standard Time,America/Asuncion|-180
Atlantic Standard Time,America/Halifax|-240|u
Venezuela Standard Time,America/Caracas|-240
Central Brazilian Standard Time,America/Cuiaba|-240
SA Western Standard Time,America/La_Paz|-240
Pacific SA Standard Time,America/Santiago|-240
Newfoundland Standard Time,America/St_Johns|-210|u
Tocantins Standard Time,America/Araguaina|-180
E. South America Standard Time,America/Sao_Paulo|-180
SA Eastern Standard Time,America/Cayenne|-180
Argentina Standard Time,America/Argentina/Buenos_Aires|-180
Greenland Standard Time,America/Godthab,America/Nuuk|-120
Montevideo Standard Time,America/Montevideo|-180
Magallanes Standard Time,America/Punta_Arenas|-180
Saint Pierre Standard Time,America/Miquelon|-180|u
Bahia Standard Time,America/Bahia|-180
UTC-02,Mid-Atlantic Standard Time|-120
Azores Standard Time,Atlantic/Azores|-60|e
Cape Verde Standard Time,Atlantic/Cape_Verde|-60
GMT Standard Time,Europe/London,Europe/Dublin,Europe/Lisbon|0|e
Greenwich Standard Time,Atlantic/Reykjavik|0
Sao Tome Standard Time,Africa/Sao_Tome|0
Morocco Standard Time,Africa/Casablanca|60
W. Europe Standard Time,Europe/Berlin,Europe/Amsterdam,Europe/Rome,Europe/Stockholm,Europe/Vienna,Europe/Zurich|60|e
Central Europe Standard Time,Europe/Budapest,Europe/Prague|60|e
Romance Standard Time,Europe/Paris,Europe/Madrid,Europe/Brussels,Europe/Copenhagen|60|e
Central European Standard Time,Europe/Warsaw|60|e
W. Central Africa Standard Time,Africa/Lagos|60
Jordan Standard Time,Asia/Amman|180
GTB Standard Time,Europe/Bucharest,Europe/Athens|120|e
Middle East Standard Time,Asia/Beirut|120|e
Egypt Standard Time,Africa/Cairo|120
E. Europe Standard Time,Europe/Chisinau|120|e
Syria Standard Time,Asia/Damascus|180
West Bank Standard Time,Asia/Hebron|120|e
South Africa Standard Time,Africa/Johannesburg|120
FLE Standard Time,Europe/Kiev,Europe/Kyiv,Europe/Helsinki|120|e
Israel Standard Time,Asia/Jerusalem|120|e
South Sudan Standard Time,Africa/Juba|120
Kaliningrad Standard Time,Europe/Kaliningrad|120
Sudan Standard Time,Africa/Khartoum|120
Libya Standard Time,Africa/Tripoli|120
Namibia Standard Time,Africa/Windhoek|120
Arabic Standard Time,Asia/Baghdad|180
Turkey Standard Time,Europe/Istanbul|180
Arab Standard Time,Asia/Riyadh|180
Belarus Standard Time,Europe/Minsk|180
Russian Standard Time,Europe/Moscow|180
E. Africa Standard Time,Africa/Nairobi|180
Volgograd Standard Time,Europe/Volgograd|180
Iran Standard Time,Asia/Tehran|210
Arabian Standard Time,Asia/Dubai|240
Astrakhan Standard Time,Europe/Astrakhan|240
Azerbaijan Standard Time,Asia/Baku|240
Russia Time Zone 3,Europe/Samara|240
Mauritius Standard Time,Indian/Mauritius|240
Saratov Standard Time,Europe/Saratov|240
Georgian Standard Time,Asia/Tbilisi|240
Caucasus Standard Time,Asia/Yerevan|240
Afghanistan Standard Time,Asia/Kabul|270
West Asia Standard Time,Asia/Tashkent|300
Ekaterinburg Standard Time,Asia/Yekaterinburg|300
Pakistan Standard Time,Asia/Karachi|300
Qyzylorda Standard Time,Asia/Qyzylorda|300
India Standard Time,Asia/Kolkata,Asia/Calcutta|330
Sri Lanka Standard Time,Asia/Colombo|330
Nepal Standard Time,Asia/Kathmandu|345
Central Asia Standard Time,Asia/Bishkek|360
Bangladesh Standard Time,Asia/Dhaka|360
Omsk Standard Time,Asia/Omsk|360
Myanmar Standard Time,Asia/Yangon|390
SE Asia Standard Time,Asia/Bangkok,Asia/Jakarta,Asia/Ho_Chi_Minh,Asia/Saigon|420
Altai Standard Time,Asia/Barnaul|420
W. Mongolia Standard Time,Asia/Hovd|420
North Asia Standard Time,Asia/Krasnoyarsk|420
N. Central Asia Standard Time,Asia/Novosibirsk|420
Tomsk Standard Time,Asia/Tomsk|420
China Standard Time,Asia/Shanghai,Asia/Chongqing,Asia/Hong_Kong,Asia/Macau,Asia/Urumqi,PRC|480
North Asia East Standard Time,Asia/Irkutsk|480
Singapore Standard Time,Asia/Singapore,Asia/Kuala_Lumpur,Asia/Manila|480
W. Australia Standard Time,Australia/Perth|480
Taipei Standard Time,Asia/Taipei|480
Ulaanbaatar Standard Time,Asia/Ulaanbaatar|480
Aus Central W. Standard Time,Australia/Eucla|525
Transbaikal Standard Time,Asia/Chita|540
Tokyo Standard Time,Asia/Tokyo|540
North Korea Standard Time,Asia/Pyongyang|540
Korea Standard Time,Asia/Seoul|540
Yakutsk Standard Time,Asia/Yakutsk|540
Cen. Australia Standard Time,Australia/Adelaide|570|a
AUS Central Standard Time,Australia/Darwin|570
E. Australia Standard Time,Australia/Brisbane|600
AUS Eastern Standard Time,Australia/Sydney,Australia/Melbourne,Australia/Canberra|600|a
West Pacific Standard Time,Pacific/Port_Moresby|600
Tasmania Standard Time,Australia/Hobart|600|a
Vladivostok Standard Time,Asia/Vladivostok|600
Lord Howe Standard Time,Australia/Lord_Howe|630
Bougainville Standard Time,Pacific/Bougainville|660
Russia Time Zone 10,Asia/Srednekolymsk|660
Magadan Standard Time,Asia/Magadan|660
Norfolk Standard Time,Pacific/Norfolk|660|a
Sakhalin Standard Time,Asia/Sakhalin|660
Central Pacific Standard Time,Pacific/Guadalcanal|660
Russia Time Zone 11,Kamchatka Standard Time,Asia/Kamchatka|720
New Zealand Standard Time,Pacific/Auckland|720|z
UTC+12|720
Fiji Standard Time,Pacific/Fiji|720
Chatham Islands Standard Time,Pacific/Chatham|765|z
UTC+13|780
Tonga Standard Time,Pacific/Tongatapu|780
Samoa Standard Time,Pacific/Apia|780
Line Islands Standard Time,Pacific/Kiritimati|840";
