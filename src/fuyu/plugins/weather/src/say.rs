use fuyu_plugin::Env;

use crate::civil::{iso_of, minutes_of};
use crate::model::{Entry, Forecast, Hazard, Kind, Main, Problem, Source, SourceFailure, beaufort, fixed, is_known, main_problem, temp_words, whole};
use crate::sources::Ask;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prefs {
    pub source: Option<Source>,
    pub falls_back: bool,
    pub fahrenheit: bool,
    pub wind_unit: String,
    pub twelve: bool,
    pub minutes: u64,
    pub feels: bool,
    pub pop: bool,
    pub humidity: bool,
    pub wind: bool,
    pub sun_uv: bool,
    pub air: bool,
    pub hours: usize,
    pub days: usize,
    pub on_bar: bool,
    pub bar_style: String,
    pub rain_alert: bool,
    pub lead_minutes: i64,
    pub extreme_alert: bool,
    pub quiet: bool,
    pub quiet_from: String,
    pub quiet_to: String,
}

impl Prefs {
    pub fn read(env: &Env) -> Self {
        let on = |key: &str, usual: bool| env.setting::<Option<bool>>(key).unwrap_or(usual);
        let count = |key: &str, usual: u64| env.setting::<Option<u64>>(key).unwrap_or(usual);
        let word = |key: &str, usual: &str| env.setting::<Option<String>>(key).unwrap_or_else(|| usual.to_owned());
        Self {
            source: Source::read(&word("weatherSource", "auto")),
            falls_back: on("autoFallback", true),
            fahrenheit: word("units", "celsius") == "fahrenheit",
            wind_unit: word("windUnit", "kmh"),
            twelve: word("timeFormat", "system") == "12",
            minutes: count("refreshMinutes", 30).clamp(30, 180),
            feels: on("showFeels", true),
            pop: on("showPop", true),
            humidity: on("showHumidity", false),
            wind: on("showWind", false),
            sun_uv: on("showSunUv", false),
            air: on("showAqi", false),
            hours: count("hours", 6) as usize,
            days: count("forecastDays", 7) as usize,
            on_bar: on("showOnBar", false),
            bar_style: word("barStyle", "icon"),
            rain_alert: on("rainAlert", false),
            lead_minutes: count("rainLeadMinutes", 60) as i64,
            extreme_alert: on("extremeAlert", false),
            quiet: on("quietHours", false),
            quiet_from: word("quietStart", "22:00"),
            quiet_to: word("quietEnd", "07:00"),
        }
    }

    pub fn interval(&self) -> u64 {
        if self.rain_alert || self.extreme_alert { self.minutes.min(30) } else { self.minutes }
    }

    pub fn ask(&self, now_ms: i64) -> Ask {
        Ask { source: self.source, falls_back: self.falls_back, days: self.days, air: self.air, now_ms }
    }

    pub fn temp(&self, celsius: f64) -> String {
        temp_words(celsius, self.fahrenheit)
    }
}

pub fn condition(code: u16, short: bool, env: &Env) -> String {
    if !is_known(code) {
        return env.t("cond.unknown").to_owned();
    }
    env.t(&format!("cond.{}{code}", if short { 's' } else { 'l' })).to_owned()
}

pub fn clock(iso: &str, prefs: &Prefs, env: &Env) -> String {
    let Some(of_day) = minutes_of(iso).map(|at| at.rem_euclid(1_440)) else { return iso.to_owned() };
    let (hour, minute) = (of_day / 60, of_day % 60);
    if !prefs.twelve {
        return format!("{hour:02}:{minute:02}");
    }
    let key = if hour < 12 { "stat.am" } else { "stat.pm" };
    env.tf(key, &[("h", &if hour % 12 == 0 { 12 } else { hour % 12 }), ("m", &format!("{minute:02}"))])
}

pub fn wind(kmh: f64, prefs: &Prefs, env: &Env) -> String {
    match prefs.wind_unit.as_str() {
        "bft" => env.tf("stat.windBft", &[("n", &beaufort(kmh))]),
        "ms" => format!("{} m/s", fixed(kmh / 3.6, 1)),
        "mph" => format!("{} mph", whole(kmh / 1.609_344)),
        _ => format!("{} km/h", whole(kmh)),
    }
}

pub fn hazard(hazard: &Hazard, place: &str, prefs: &Prefs, env: &Env) -> String {
    let label = env.t(&format!("alert.{}", hazard.kind)).to_owned();
    let detail = hazard.wind.map(|kmh| wind(kmh, prefs, env));
    let key = match (hazard.now, detail.is_some()) {
        (true, false) => "alert.nowBody",
        (true, true) => "alert.nowDetailBody",
        (false, false) => "alert.soonBody",
        (false, true) => "alert.soonDetailBody",
    };
    let (time, detail) = (clock(&hazard.time, prefs, env), detail.unwrap_or_default());
    env.tf(key, &[("place", &place), ("time", &time), ("label", &label), ("detail", &detail)])
}

pub fn view_of(entry: &Entry, prefs: &Prefs, now_ms: i64) -> Forecast {
    let mut forecast = entry.forecast.after(now_ms - entry.fetched_at);
    forecast.daily.truncate(prefs.days);
    forecast
}

pub fn updated(at_local: i64, now_local: i64, prefs: &Prefs, env: &Env) -> String {
    let iso = iso_of(at_local.div_euclid(60_000));
    let time = clock(&iso, prefs, env);
    let is_today = at_local.div_euclid(86_400_000) == now_local.div_euclid(86_400_000);
    let time = if is_today { time } else { format!("{} {time}", short_date(&iso)) };
    env.tf("page.updatedAt", &[("time", &time)])
}

pub fn short_date(iso: &str) -> String {
    let part = |from: usize| iso.get(from..from + 2).map_or("", |text| text.trim_start_matches('0')).to_owned();
    format!("{}/{}", part(5), part(8))
}

pub struct Trouble {
    pub short: String,
    pub line: String,
    pub details: Vec<String>,
}

fn sources(failures: &[SourceFailure], prefix: &str, env: &Env) -> Trouble {
    let name = match main_problem(failures) {
        Main::Offline => "Offline",
        Main::Unreachable => "Unreachable",
        Main::Blocked => "Blocked",
        Main::Failed => "Failed",
    };
    let name = if prefix.is_empty() { name.to_ascii_lowercase() } else { format!("{prefix}{name}") };
    let word = |end: &str| env.t(&format!("problem.{name}{end}")).to_owned();
    let (short, hint) = (word("Short"), word("Hint"));
    let reason = |one: &SourceFailure| {
        let kind = env.t(match one.kind {
            Kind::NoConnection => "problem.kindNoConnection",
            Kind::Blocked => "problem.kindBlocked",
            Kind::Source => "problem.kindSource",
        });
        let from = if one.from.starts_with("source.") { env.t(one.from) } else { one.from };
        env.tf("problem.sourceLine", &[("source", &from), ("reason", &format!("{kind} ({})", one.code))])
    };
    Trouble { line: env.tf("problem.line", &[("short", &short), ("hint", &hint)]), short, details: failures.iter().map(reason).collect() }
}

pub fn trouble(problem: &Problem, env: &Env) -> Trouble {
    match problem {
        Problem::NoPlace(city) => Trouble {
            short: env.t("problem.widgetNoPlace").to_owned(),
            line: env.tf("problem.noPlace", &[("city", city)]),
            details: Vec::new(),
        },
        Problem::Sources(failures) => sources(failures, "", env),
    }
}

pub fn search_trouble(failures: &[SourceFailure], env: &Env) -> Trouble {
    sources(failures, "search", env)
}
