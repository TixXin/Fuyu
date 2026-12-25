use fuyu_plugin::Failure;
use fuyu_system_base::timer::Pace;
use serde_json::Value;

use crate::civil::{MINUTE_MS, iso_of, minutes_of};
use crate::model::{City, Current, Day, Forecast, Hour, Soon, coords_id, fixed};
use crate::web::{Web, bad, list, number, part, parts, raw, words};
use crate::zone::offset_minutes_at_utc;

pub fn local_minutes(utc: i64, city: &City) -> i64 {
    let by_zone = offset_minutes_at_utc(&city.timezone, utc * MINUTE_MS).map(i64::from);
    let guess = || match city.longitude {
        _ if city.is_china() => 480,
        Some(lon) => (lon / 15.0).round() as i64 * 60,
        None => 0,
    };
    utc + by_zone.unwrap_or_else(guess)
}

pub fn metno_code(symbol: &str) -> u16 {
    const RULES: [(&str, u16); 11] = [
        ("thunder", 95), ("heavysnow", 75), ("snowshowers", 85), ("snow", 71), ("sleet", 66), ("heavyrainshowers", 82),
        ("rainshowers", 80), ("heavyrain", 65), ("lightrain", 61), ("rain", 63), ("fog", 45),
    ];
    if let Some((_, code)) = RULES.iter().find(|(word, _)| symbol.contains(word)) {
        return *code;
    }
    match symbol.split('_').next().unwrap_or("") {
        "cloudy" => 3,
        "fair" => 1,
        "clearsky" => 0,
        _ => 2,
    }
}

fn feels(temp: f64, humidity: f64, wind: f64) -> f64 {
    let felt = if temp <= 10.0 && wind >= 4.8 {
        let blown = wind.powf(0.16);
        13.12 + 0.6215 * temp - 11.37 * blown + 0.3965 * temp * blown
    } else {
        let vapour = humidity / 100.0 * 6.105 * (17.27 * temp / (237.7 + temp)).exp();
        temp + 0.33 * vapour - 0.7 * (wind / 3.6) - 4.0
    };
    (felt * 10.0).round() / 10.0
}

fn chance(mm: f64) -> f64 {
    match mm {
        mm if mm <= 0.0 => 0.0,
        mm if mm < 0.2 => 30.0,
        mm if mm < 1.0 => 55.0,
        mm if mm < 3.0 => 75.0,
        _ => 90.0,
    }
}

fn is_daytime(iso: &str) -> bool {
    iso.get(11..13).is_some_and(|hour| ("06".."18").contains(&hour))
}

pub async fn read_metno(body: &str, city: &City, pace: &mut Pace) -> Result<Forecast, Failure> {
    let top = parts(body, pace).await?;
    let inner = parts(raw(&top, "properties"), pace).await?;
    let mut made = Forecast::default();
    for point in list(raw(&inner, "timeseries"), 120, pace).await {
        let Some(utc) = minutes_of(words(&point["time"])) else { continue };
        let data = &point["data"];
        let details = &data["instant"]["details"];
        let Some(temp) = number(&details["air_temperature"]) else { continue };
        let time = iso_of(local_minutes(utc, city));
        let (next, later) = (&data["next_1_hours"], &data["next_6_hours"]);
        let either = |look: &dyn Fn(&Value) -> Value| Some(look(next)).filter(|value| !value.is_null()).unwrap_or_else(|| look(later));
        let symbol = either(&|part| part["summary"]["symbol_code"].clone());
        let symbol = words(&symbol);
        let mm = number(&either(&|part| part["details"]["precipitation_amount"].clone())).unwrap_or(0.0);
        let wind = (number(&details["wind_speed"]).unwrap_or(0.0) * 36.0).round() / 10.0;
        let (code, pop) = (metno_code(symbol), chance(mm));
        let day = u8::from(if symbol.is_empty() { is_daytime(&time) } else { !symbol.ends_with("_night") });
        if made.now.is_empty() {
            let humidity = number(&details["relative_humidity"]).unwrap_or(0.0);
            let rain = number(&next["details"]["precipitation_amount"]).unwrap_or(0.0);
            made.now.clone_from(&time);
            made.current = Current { temp, feels: feels(temp, humidity, wind), humidity, wind, code, day, mm: rain, uv: None };
        }
        if made.soon.len() < 4 && next.is_object() {
            made.soon.push(Soon { time: time.clone(), mm });
        }
        match made.daily.last().is_some_and(|known| known.date == time[..10]) {
            true => {
                let Some(known) = made.daily.last_mut() else { continue };
                known.max = known.max.max(temp);
                known.min = known.min.min(temp);
                known.code = known.code.max(code);
                known.pop = known.pop.max(pop);
            }
            false if made.daily.len() >= 7 => break,
            false => made.daily.push(Day { date: time[..10].to_owned(), code, max: temp, min: temp, pop, ..Day::default() }),
        }
        if made.hourly.len() < 24 {
            made.hourly.push(Hour { time, temp, pop, code, day, wind: Some(wind), uv: None });
        }
    }
    if made.now.is_empty() { Err(bad("no forecast in the answer")) } else { Ok(made) }
}

fn place(city: &City) -> Result<(f64, f64), Failure> {
    city.coords().ok_or_else(|| bad("the place has no coordinates"))
}

pub async fn fetch_metno(web: &Web, city: &City, pace: &mut Pace) -> Result<Forecast, Failure> {
    let (lat, lon) = place(city)?;
    let url = format!("https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={}&lon={}", fixed(lat, 4), fixed(lon, 4));
    let body = web.get(url, None, pace).await?;
    read_metno(&body, city, pace).await
}

pub fn wttr_code(code: f64) -> u16 {
    match code as u16 {
        113 => 0,
        116 => 2,
        119 | 122 => 3,
        143 | 248 | 260 => 45,
        200 | 386 | 389 | 392 | 395 => 95,
        182 | 185 | 281 | 284 | 311 | 314 | 317 | 320 | 362 | 365 | 374 | 377 => 66,
        230 | 335 | 338 | 371 => 75,
        179 | 227 | 323 | 326 | 329 | 332 | 368 => 71,
        305 | 308 | 359 => 65,
        299 | 302 | 356 => 63,
        176 | 263 | 266 | 293 | 296 | 353 => 61,
        _ => 2,
    }
}

fn half_day(date: &str, text: &str) -> Option<String> {
    let (clock, half) = text.trim().split_once(' ')?;
    let (hour, minute) = clock.split_once(':')?;
    let (hour, minute) = (hour.parse::<u32>().ok()? % 12, minute.parse::<u32>().ok()?);
    let hour = if half.trim().eq_ignore_ascii_case("PM") { hour + 12 } else { hour };
    let iso = format!("{}T{hour:02}:{minute:02}", date.get(..10)?);
    minutes_of(&iso).map(|_| iso)
}

pub async fn read_wttr(body: &str, city: &City, now_ms: i64, pace: &mut Pace) -> Result<Forecast, Failure> {
    let top = parts(body, pace).await?;
    let seen = part(&top, "current_condition", pace).await;
    let seen = &seen[0];
    let temp = number(&seen["temp_C"]).ok_or_else(|| bad("no temperature"))?;
    let observed = words(&seen["localObsDateTime"]).split_once(' ').and_then(|(date, clock)| half_day(date, clock));
    let now = observed.unwrap_or_else(|| iso_of(local_minutes(now_ms.div_euclid(MINUTE_MS), city)));
    let hour_start = format!("{}:00", &now[..13]);
    let mut made = Forecast::default();
    for day in list(raw(&top, "weather"), 7, pace).await {
        let date = words(&day["date"]).to_owned();
        let (Some(max), Some(min)) = (number(&day["maxtempC"]), number(&day["mintempC"])) else { continue };
        let (mut worst, mut wettest) = (None, 0.0_f64);
        for slot in day["hourly"].as_array().into_iter().flatten() {
            let clock = format!("{:0>4}", words(&slot["time"]));
            let time = format!("{date}T{}:{}", clock.get(..2).unwrap_or("00"), clock.get(2..4).unwrap_or("00"));
            let code = wttr_code(number(&slot["weatherCode"]).unwrap_or(116.0));
            let pop = number(&slot["chanceofrain"]).unwrap_or(0.0);
            worst = worst.max(Some(code));
            wettest = wettest.max(pop);
            let Some(temp) = number(&slot["tempC"]).filter(|_| time >= hour_start && made.hourly.len() < 24) else { continue };
            if made.soon.len() < 2 {
                made.soon.push(Soon { time: time.clone(), mm: number(&slot["precipMM"]).unwrap_or(0.0) });
            }
            let day = u8::from(is_daytime(&time));
            made.hourly.push(Hour { time, temp, pop, code, day, wind: number(&slot["windspeedKmph"]), uv: number(&slot["uvIndex"]) });
        }
        let sun = &day["astronomy"][0];
        made.daily.push(Day {
            code: worst.unwrap_or(2),
            max,
            min,
            pop: wettest,
            sunrise: half_day(&date, words(&sun["sunrise"])),
            sunset: half_day(&date, words(&sun["sunset"])),
            uv_max: number(&day["uvIndex"]),
            date,
        });
    }
    made.current = Current {
        temp,
        feels: number(&seen["FeelsLikeC"]).unwrap_or(temp),
        humidity: number(&seen["humidity"]).unwrap_or(0.0),
        wind: number(&seen["windspeedKmph"]).unwrap_or(0.0),
        code: wttr_code(number(&seen["weatherCode"]).unwrap_or(116.0)),
        day: u8::from(is_daytime(&now)),
        mm: number(&seen["precipMM"]).unwrap_or(0.0),
        uv: number(&seen["uvIndex"]),
    };
    made.now = now;
    Ok(made)
}

pub async fn fetch_wttr(web: &Web, city: &City, now_ms: i64, pace: &mut Pace) -> Result<Forecast, Failure> {
    let (lat, lon) = place(city)?;
    let body = web.get(format!("https://wttr.in/{}?format=j1", coords_id(lat, lon)), None, pace).await?;
    read_wttr(&body, city, now_ms, pace).await
}
