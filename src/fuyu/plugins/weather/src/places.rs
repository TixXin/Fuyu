use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use fuyu_plugin::Failure;
use fuyu_system_base::timer::Pace;
use serde_json::Value;

use crate::model::{City, SourceFailure, coords_id, has_han};
use crate::web::{Web, bad, encode, failure_of, list, number, parts, raw, words};

const MOST: usize = 8;

async fn both<A: Future, B: Future>(one: A, other: B) -> (A::Output, B::Output) {
    let (mut one, mut other) = (pin!(one), pin!(other));
    let (mut first, mut second) = (None, None);
    poll_fn(move |cx| {
        if first.is_none()
            && let Poll::Ready(done) = one.as_mut().poll(cx)
        {
            first = Some(done);
        }
        if second.is_none()
            && let Poll::Ready(done) = other.as_mut().poll(cx)
        {
            second = Some(done);
        }
        match (first.take(), second.take()) {
            (Some(a), Some(b)) => Poll::Ready((a, b)),
            (a, b) => {
                (first, second) = (a, b);
                Poll::Pending
            }
        }
    })
    .await
}

fn made(name: &str, region: &str, country: &str, code: &str, zone: &str, lat: f64, lon: f64) -> City {
    City {
        id: coords_id(lat, lon),
        query: name.to_owned(),
        name: name.to_owned(),
        region: region.to_owned(),
        country: country.to_owned(),
        country_code: code.to_ascii_uppercase(),
        timezone: zone.to_owned(),
        latitude: Some(lat),
        longitude: Some(lon),
        ..City::default()
    }
}

async fn open_meteo(web: &Web, name: &str) -> Result<Vec<City>, Failure> {
    let pace = &mut web.pace();
    let language = if has_han(name) { "zh" } else { "en" };
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=10&format=json&language={language}&name={}", encode(name));
    let body = web.get(url, None, pace).await?;
    let top = parts(&body, pace).await?;
    let read = |item: &Value| {
        let (lat, lon) = (number(&item["latitude"])?, number(&item["longitude"])?);
        let said = Some(words(&item["name"])).filter(|said| !said.is_empty()).unwrap_or(name);
        let word = |key: &str| words(&item[key]).to_owned();
        Some(made(said, &word("admin1"), &word("country"), &word("country_code"), &word("timezone"), lat, lon))
    };
    Ok(list(raw(&top, "results"), 10, pace).await.iter().filter_map(read).collect())
}

fn is_place(item: &Value) -> bool {
    let (key, value) = (words(&item["properties"]["osm_key"]), words(&item["properties"]["osm_value"]));
    matches!(key, "" | "place" | "boundary") || matches!(value, "administrative" | "city" | "town" | "county")
}

async fn photon(web: &Web, whole: &str, name: &str) -> Result<Vec<City>, Failure> {
    let pace = &mut web.pace();
    let body = web.get(format!("https://photon.komoot.io/api/?limit=10&q={}", encode(whole)), None, pace).await?;
    let top = parts(&body, pace).await?;
    let mut found = list(raw(&top, "features"), 10, pace).await;
    if found.iter().any(is_place) {
        found.retain(is_place);
    }
    let read = |item: &Value| {
        let (lon, lat) = (number(&item["geometry"]["coordinates"][0])?, number(&item["geometry"]["coordinates"][1])?);
        let said = &item["properties"];
        let first = |keys: [&str; 3]| keys.into_iter().map(|key| words(&said[key])).find(|text| !text.is_empty());
        let name = first(["name", "city", "county"]).unwrap_or(name);
        let region = first(["state", "county", "city"]).filter(|region| *region != name).unwrap_or("");
        Some(made(name, region, words(&said["country"]), words(&said["countrycode"]), "", lat, lon))
    };
    Ok(found.iter().filter_map(read).collect())
}

fn bare(name: &str) -> &str {
    name.strip_suffix(['市', '县', '区', '省']).unwrap_or(name)
}

fn is_same(a: &City, b: &City) -> bool {
    let (Some(one), Some(other)) = (a.coords(), b.coords()) else { return false };
    let within = |limit: f64| (one.0 - other.0).abs() < limit && (one.1 - other.1).abs() < limit;
    let start = |city: &City| city.region.chars().take(2).collect::<String>();
    let same_region = !a.region.is_empty() && !b.region.is_empty() && start(a) == start(b);
    within(0.01) || (within(0.25) && same_region && bare(&a.name) == bare(&b.name))
}

fn score(city: &City, name: &str, hint: &str) -> i32 {
    let (name, said) = (name.to_ascii_lowercase(), city.name.to_ascii_lowercase());
    let mut score = match () {
        () if said == name => 100,
        () if bare(&said) == name => 105,
        () if said.starts_with(&name) => 60,
        () => 0,
    };
    if city.name.ends_with(['市', '县', '区']) {
        score += 15;
    }
    if city.name.ends_with(['村', '屯', '组']) {
        score -= 25;
    }
    if !city.region.is_empty() {
        score += 10;
    }
    let holds = |text: &String| !text.is_empty() && text.to_ascii_lowercase().contains(hint);
    if !hint.is_empty() && [&city.region, &city.country, &city.country_code].into_iter().any(holds) {
        score += 200;
    }
    score
}

pub async fn search(web: &Web, typed: &str) -> Result<Vec<City>, Vec<SourceFailure>> {
    let typed = typed.trim();
    let (name, hint) = typed.split_once([',', '，']).unwrap_or((typed, ""));
    let (name, hint) = (name.trim(), hint.trim().to_ascii_lowercase());
    if name.is_empty() {
        return Ok(Vec::new());
    }
    let found = match both(open_meteo(web, name), photon(web, typed, name)).await {
        (Err(one), Err(other)) => return Err(vec![failure_of("Open-Meteo", one), failure_of("Photon", other)]),
        (one, other) if has_han(name) => [other.unwrap_or_default(), one.unwrap_or_default()].concat(),
        (one, other) => [one.unwrap_or_default(), other.unwrap_or_default()].concat(),
    };
    let mut ranked: Vec<(i32, City)> = Vec::new();
    for city in found {
        let points = score(&city, name, &hint);
        let at = ranked.iter().position(|(other, _)| *other < points).unwrap_or(ranked.len());
        ranked.insert(at, (points, city));
    }
    let mut kept: Vec<City> = Vec::new();
    for (_, city) in ranked {
        match kept.iter().position(|known| is_same(known, &city)) {
            Some(at) => {
                let known = &mut kept[at];
                if known.timezone.is_empty() {
                    known.timezone = city.timezone;
                }
                if known.country_code.is_empty() {
                    known.country_code = city.country_code;
                }
            }
            None if kept.len() < MOST => kept.push(city),
            None => {}
        }
    }
    Ok(kept)
}

fn located(body: &Value) -> Result<City, Failure> {
    let near = |key: &str, limit: f64| number(&body[key]).filter(|value| value.abs() <= limit);
    let (Some(lat), Some(lon)) = (near("latitude", 90.0), near("longitude", 180.0)) else {
        return Err(bad("no coordinates"));
    };
    let (region, country) = (words(&body["region"]), words(&body["country"]));
    let name = [words(&body["city"]), region, country].into_iter().find(|name| !name.is_empty()).ok_or_else(|| bad("no name"))?;
    let zone = Some(words(&body["timezone"]["id"])).filter(|zone| !zone.is_empty()).unwrap_or_else(|| words(&body["timezone"]));
    let other = |text: &'_ str| if text == name { String::new() } else { text.to_owned() };
    Ok(made(name, &other(region), &other(country), words(&body["country_code"]), zone, lat, lon))
}

async fn ask(web: &Web, url: &str, pace: &mut Pace) -> Result<City, Failure> {
    let body = web.get(url.to_owned(), None, pace).await?;
    pace.spend(body.len()).await;
    let body: Value = serde_json::from_str(&body).map_err(|_| bad("the answer is not JSON"))?;
    if body["success"] == Value::Bool(false) { Err(bad("the lookup failed")) } else { located(&body) }
}

pub async fn locate(web: Web) -> Result<City, Failure> {
    let mut pace = web.pace();
    match ask(&web, "https://ipwho.is/", &mut pace).await {
        Ok(city) => Ok(city),
        Err(_) => ask(&web, "https://get.geojs.io/v1/ip/geo.json", &mut pace).await,
    }
}
