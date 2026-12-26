use fuyu_plugin::Failure;
use fuyu_system_base::timer::Pace;
use serde_json::Value;

use crate::model::{City, Current, Day, Forecast};
use crate::web::{Web, bad, encode, list, number, words};

const HOME: &str = "https://www.nmc.cn/";
const ENDINGS: [&str; 11] = ["特别行政区", "自治区", "自治州", "自治县", "自治旗", "地区", "省", "市", "盟", "县", "区"];

fn bare(name: &str) -> &str {
    let name = name.trim();
    let end = |ending: &&str| name.strip_suffix(*ending);
    ENDINGS.iter().find_map(end).or_else(|| name.strip_suffix('旗')).unwrap_or(name)
}

fn valid(value: &Value) -> Option<f64> {
    number(value).filter(|number| number.abs() < 999.0)
}

fn valid_words(value: &Value) -> &str {
    Some(words(value)).filter(|text| !matches!(*text, "-" | "9999")).unwrap_or("")
}

pub fn code_of(info: &str) -> u16 {
    const RULES: [(&str, u16); 21] = [
        ("冰雹", 96), ("雷", 95), ("冻雨", 66), ("暴雪", 75), ("大雪", 75), ("中雪", 73), ("阵雪", 85), ("雪", 71), ("暴雨", 65),
        ("大雨", 65), ("强阵雨", 82), ("阵雨", 80), ("中雨", 63), ("毛毛雨", 51), ("雨", 61), ("雾", 45), ("霾", 45), ("沙", 45),
        ("尘", 45), ("阴", 3), ("多云", 2),
    ];
    let hit = RULES.iter().find(|(word, _)| info.contains(word)).map(|(_, code)| *code);
    hit.unwrap_or(if info.contains('晴') { 0 } else { 2 })
}

fn clock(value: &Value) -> Option<String> {
    let text = words(value).get(..16)?;
    let iso = format!("{}T{}", &text[..10], text.get(11..)?);
    crate::civil::minutes_of(&iso).map(|_| iso)
}

async fn pairs(web: &Web, path: &str, name: &str, pace: &mut Pace) -> Result<Vec<(String, String)>, Failure> {
    let body = web.get(format!("{HOME}rest/province{path}"), Some(HOME), pace).await?;
    let read = list(&body, 1_000, pace).await;
    let pair = |item: &Value| (words(&item["code"]).to_owned(), words(&item[name]).to_owned());
    Ok(read.iter().map(pair).filter(|(code, name)| !code.is_empty() && !name.is_empty()).collect())
}

async fn station_of(web: &Web, city: &City, pace: &mut Pace) -> Result<String, Failure> {
    if !city.nmc_station_id.is_empty() {
        return Ok(city.nmc_station_id.clone());
    }
    let mut provinces = web.known(|known| known.provinces.clone());
    if provinces.is_empty() {
        provinces = pairs(web, "", "name", pace).await?;
        web.known(|known| known.provinces.clone_from(&provinces));
    }
    let region = bare(if city.region.is_empty() { &city.name } else { &city.region });
    let is_in = |name: &str| !region.is_empty() && (bare(name).contains(region) || region.contains(bare(name)));
    let mut wanted: Vec<String> = provinces.iter().filter(|(_, name)| is_in(name)).map(|(code, _)| code.clone()).collect();
    if wanted.is_empty() {
        wanted = provinces.into_iter().filter(|(_, name)| bare(name) == bare(&city.name)).map(|(code, _)| code).collect();
    }
    let clean = bare(&city.name);
    for province in wanted {
        let kept = web.known(|known| known.by_province.iter().find(|(code, _)| *code == province).map(|(_, all)| all.clone()));
        let stations = match kept {
            Some(kept) => kept,
            None => {
                let found = pairs(web, &format!("/{}", encode(&province)), "city", pace).await?;
                if !found.is_empty() {
                    web.known(|known| known.by_province.push((province, found.clone())));
                }
                found
            }
        };
        let by = |test: &dyn Fn(&str) -> bool| stations.iter().find(|(_, name)| test(name)).map(|(code, _)| code.clone());
        let hit = by(&|name| name == city.name || name == clean)
            .or_else(|| by(&|name| bare(name) == clean))
            .or_else(|| by(&|name| !clean.is_empty() && (name.contains(clean) || clean.contains(name))));
        if let Some(code) = hit {
            return Ok(code);
        }
    }
    Err(bad("no weather station for this place"))
}

pub fn read(body: &Value) -> Result<Forecast, Failure> {
    let (real, details) = (&body["data"]["real"], &body["data"]["predict"]["detail"]);
    let temp = valid(&real["weather"]["temperature"]).ok_or_else(|| bad("no temperature"))?;
    let now = clock(&real["publish_time"]).ok_or_else(|| bad("no time"))?;
    let (sunrise, sunset) = (clock(&real["sunriseSunset"]["sunrise"]), clock(&real["sunriseSunset"]["sunset"]));
    let all: Vec<&Value> = details.as_array().into_iter().flatten().filter(|day| !words(&day["date"]).is_empty()).collect();
    let coming: Vec<&Value> = all.iter().copied().filter(|day| words(&day["date"]) >= &now[..10]).collect();
    let used = if coming.is_empty() { all } else { coming };
    let info = |day: &Value| {
        let by_day = valid_words(&day["day"]["weather"]["info"]);
        if by_day.is_empty() { valid_words(&day["night"]["weather"]["info"]).to_owned() } else { by_day.to_owned() }
    };
    let daily = used.iter().take(7).enumerate().map(|(at, day)| {
        let (warm, cold) = (valid(&day["day"]["weather"]["temperature"]), valid(&day["night"]["weather"]["temperature"]));
        let (one, other) = (warm.or(cold).unwrap_or(temp), cold.or(warm).unwrap_or(temp));
        let rain = valid(&day["precipitation"]).unwrap_or(0.0);
        Day {
            date: words(&day["date"]).to_owned(),
            code: code_of(&info(day)),
            max: one.max(other),
            min: one.min(other),
            pop: if rain > 0.0 { (rain * 15.0).round().clamp(30.0, 95.0) } else { 0.0 },
            sunrise: sunrise.clone().filter(|_| at == 0),
            sunset: sunset.clone().filter(|_| at == 0),
            uv_max: None,
        }
    });
    let hour = |iso: &Option<String>, usual: &str| iso.as_deref().and_then(|iso| iso.get(11..13)).unwrap_or(usual).to_owned();
    let is_day = &now[11..13] >= hour(&sunrise, "06").as_str() && &now[11..13] < hour(&sunset, "18").as_str();
    let said = valid_words(&real["weather"]["info"]);
    let said = if said.is_empty() { used.first().map(|day| info(day)).unwrap_or_default() } else { said.to_owned() };
    let current = Current {
        temp,
        feels: valid(&real["weather"]["feelst"]).unwrap_or(temp),
        humidity: valid(&real["weather"]["humidity"]).unwrap_or(0.0),
        wind: (valid(&real["wind"]["speed"]).unwrap_or(0.0) * 36.0).round() / 10.0,
        code: code_of(&said),
        day: u8::from(is_day),
        mm: valid(&real["weather"]["rain"]).unwrap_or(0.0),
        uv: None,
    };
    let daily = daily.collect();
    Ok(Forecast { now, current, daily, ..Forecast::default() })
}

pub async fn fetch(web: &Web, city: &City, pace: &mut Pace) -> Result<(Forecast, String), Failure> {
    let station = station_of(web, city, pace).await?;
    let body = web.get(format!("{HOME}rest/weather?stationid={}", encode(&station)), Some(HOME), pace).await?;
    pace.spend(body.len()).await;
    let body = serde_json::from_str(&body).map_err(|_| bad("the answer is not JSON"))?;
    Ok((read(&body)?, station))
}
