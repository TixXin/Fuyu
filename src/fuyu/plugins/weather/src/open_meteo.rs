use fuyu_plugin::Failure;
use fuyu_system_base::timer::Pace;
use serde_json::Value;

use crate::model::{City, Current, Day, Forecast, Hour, Soon, fixed};
use crate::web::{Web, bad, number, part, parts, words};

const FORECAST: &str = "https://api.open-meteo.com/v1/forecast?timezone=auto&forecast_minutely_15=8&wind_speed_unit=kmh\
&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m,precipitation\
&hourly=temperature_2m,precipitation_probability,weather_code,is_day,wind_speed_10m,uv_index\
&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset,uv_index_max\
&minutely_15=precipitation";
const AIR: &str = "https://air-quality-api.open-meteo.com/v1/air-quality?timezone=auto&current=us_aqi";
const HOURS: usize = 24;

pub fn code_of(value: &Value) -> Option<u16> {
    number(value).filter(|code| (0.0..=99.0).contains(code)).map(|code| code as u16)
}

fn coords(city: &City) -> Result<(String, String), Failure> {
    city.coords().map(|(lat, lon)| (fixed(lat, 4), fixed(lon, 4))).ok_or_else(|| bad("the place has no coordinates"))
}

pub async fn read(body: &str, pace: &mut Pace) -> Result<Forecast, Failure> {
    let top = parts(body, pace).await?;
    let (current, hours) = (part(&top, "current", pace).await, part(&top, "hourly", pace).await);
    let (days, minutes) = (part(&top, "daily", pace).await, part(&top, "minutely_15", pace).await);
    let now = words(&current["time"]).to_owned();
    let hour_start = now.get(..13).map_or_else(|| now.clone(), |hour| format!("{hour}:00"));
    let none = Vec::new();
    let times = |block: &Value| -> Vec<String> {
        block["time"].as_array().unwrap_or(&none).iter().map(|time| words(time).to_owned()).collect()
    };
    let mut hourly = Vec::new();
    for (at, time) in times(&hours).into_iter().enumerate().skip_while(|(_, time)| *time < hour_start) {
        if hourly.len() >= HOURS {
            break;
        }
        let (Some(temp), Some(code)) = (number(&hours["temperature_2m"][at]), code_of(&hours["weather_code"][at])) else {
            continue;
        };
        hourly.push(Hour {
            time,
            temp,
            code,
            pop: number(&hours["precipitation_probability"][at]).unwrap_or(0.0),
            day: u8::from(number(&hours["is_day"][at]) != Some(0.0)),
            wind: number(&hours["wind_speed_10m"][at]),
            uv: number(&hours["uv_index"][at]),
        });
    }
    let mut daily = Vec::new();
    for (at, date) in times(&days).into_iter().enumerate() {
        let (Some(code), Some(max), Some(min)) =
            (code_of(&days["weather_code"][at]), number(&days["temperature_2m_max"][at]), number(&days["temperature_2m_min"][at]))
        else {
            continue;
        };
        let clock = |name: &str| days[name][at].as_str().map(str::to_owned);
        daily.push(Day {
            date,
            code,
            max,
            min,
            pop: number(&days["precipitation_probability_max"][at]).unwrap_or(0.0),
            sunrise: clock("sunrise"),
            sunset: clock("sunset"),
            uv_max: number(&days["uv_index_max"][at]),
        });
    }
    let rain = |(at, time): (usize, String)| Some(Soon { time, mm: number(&minutes["precipitation"][at])? });
    let soon = times(&minutes).into_iter().enumerate().skip_while(|(_, time)| *time < now).take(8).filter_map(rain).collect();
    let first = hourly.first();
    let temp = number(&current["temperature_2m"]).ok_or_else(|| bad("no temperature"))?;
    let code = code_of(&current["weather_code"]).or(first.map(|hour| hour.code)).ok_or_else(|| bad("no conditions"))?;
    let current = Current {
        temp,
        code,
        feels: number(&current["apparent_temperature"]).unwrap_or(temp),
        humidity: number(&current["relative_humidity_2m"]).unwrap_or(0.0),
        wind: number(&current["wind_speed_10m"]).unwrap_or(0.0),
        day: number(&current["is_day"]).map_or_else(|| first.map_or(1, |hour| hour.day), |day| u8::from(day != 0.0)),
        mm: number(&current["precipitation"]).unwrap_or(0.0),
        uv: first.and_then(|hour| hour.uv),
    };
    Ok(Forecast { now, current, hourly, daily, soon })
}

pub async fn fetch(web: &Web, city: &City, china_model: bool, days: usize, pace: &mut Pace) -> Result<Forecast, Failure> {
    let (lat, lon) = coords(city)?;
    let model = if china_model { "&models=cma_grapes_global" } else { "" };
    let url = format!("{FORECAST}&forecast_days={}&latitude={lat}&longitude={lon}{model}", days.clamp(1, 16));
    let body = web.get(url, None, pace).await?;
    read(&body, pace).await
}

pub fn fill_days(own: &mut Vec<Day>, extra: Vec<Day>) {
    let today = own.first().or(extra.first()).map(|day| day.date.clone()).unwrap_or_default();
    for found in extra {
        let at = own.iter().position(|day| day.date >= found.date).unwrap_or(own.len());
        let Some(day) = own.get_mut(at).filter(|day| day.date == found.date) else {
            if found.date >= today {
                own.insert(at, found);
            }
            continue;
        };
        if day.pop <= 0.0 {
            day.pop = found.pop;
        }
        day.uv_max = day.uv_max.or(found.uv_max);
        day.sunrise = day.sunrise.take().or(found.sunrise);
        day.sunset = day.sunset.take().or(found.sunset);
    }
}

pub fn fill_gaps(own: &mut Forecast, extra: Forecast) {
    fill_days(&mut own.daily, extra.daily);
    let last = own.hourly.last().map(|hour| hour.time.clone()).unwrap_or_default();
    for hour in &mut own.hourly {
        let Some(found) = extra.hourly.iter().find(|other| other.time == hour.time) else { continue };
        if hour.pop <= 0.0 {
            hour.pop = found.pop;
        }
        hour.uv = hour.uv.or(found.uv);
    }
    own.hourly.extend(extra.hourly.into_iter().filter(|hour| hour.time > last));
    own.hourly.truncate(HOURS);
    own.current.uv = own.current.uv.or(own.hourly.first().and_then(|hour| hour.uv));
    if own.soon.is_empty() {
        own.soon = extra.soon;
    }
}

pub async fn fetch_china(web: &Web, city: &City, days: usize, pace: &mut Pace) -> Result<Forecast, Failure> {
    let mut found = fetch(web, city, true, days, pace).await?;
    if (found.daily.len() < days || found.hourly.len() < HOURS)
        && let Ok(extra) = fetch(web, city, false, days, pace).await
    {
        fill_gaps(&mut found, extra);
    }
    Ok(found)
}

pub async fn fetch_air(web: &Web, city: &City, pace: &mut Pace) -> Result<f64, Failure> {
    let (lat, lon) = coords(city)?;
    let body = web.get(format!("{AIR}&latitude={lat}&longitude={lon}"), None, pace).await?;
    let top = parts(&body, pace).await?;
    let current = part(&top, "current", pace).await;
    number(&current["us_aqi"]).map(f64::round).ok_or_else(|| bad("no air quality"))
}
