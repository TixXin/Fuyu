use fuyu_plugin::Failure;
use fuyu_system_base::timer::Pace;

use crate::model::{City, Forecast, Problem, Source, source_chain};
use crate::web::{Web, failure_of};
use crate::{nmc, open_meteo, places, world};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub source: Option<Source>,
    pub falls_back: bool,
    pub days: usize,
    pub air: bool,
    pub now_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub city: City,
    pub forecast: Forecast,
    pub source: Source,
    pub fell_back: bool,
    pub aqi: Option<f64>,
}

async fn from(web: &Web, source: Source, city: &mut City, ask: Ask, pace: &mut Pace) -> Result<Forecast, Failure> {
    match source {
        Source::OpenMeteo => open_meteo::fetch(web, city, false, ask.days, pace).await,
        Source::OpenMeteoCma => open_meteo::fetch_china(web, city, ask.days, pace).await,
        Source::Metno => world::fetch_metno(web, city, pace).await,
        Source::Wttr => world::fetch_wttr(web, city, ask.now_ms, pace).await,
        Source::Nmc => {
            let (mut own, station) = nmc::fetch(web, city, pace).await?;
            city.nmc_station_id = station;
            if (ask.source.is_none() || ask.falls_back)
                && let Ok(extra) = open_meteo::fetch_china(web, city, ask.days, pace).await
            {
                if !extra.now.is_empty() {
                    own.now = extra.now;
                }
                own.current.uv = extra.current.uv;
                own.hourly = extra.hourly;
                own.soon = extra.soon;
                open_meteo::fill_days(&mut own.daily, extra.daily);
            }
            Ok(own)
        }
    }
}

pub async fn fetch(web: Web, mut city: City, ask: Ask) -> Result<Found, Problem> {
    let mut pace = web.pace();
    if city.coords().is_none() {
        let found = places::search(&web, &city.query).await.map_err(Problem::Sources)?;
        let Some(first) = found.into_iter().next() else {
            return Err(Problem::NoPlace(city.query));
        };
        city = City { query: city.query, ..first };
    }
    let mut failures = Vec::new();
    for source in source_chain(ask.source, &city, ask.falls_back) {
        match from(&web, source, &mut city, ask, &mut pace).await {
            Ok(forecast) => {
                let aqi = if ask.air { open_meteo::fetch_air(&web, &city, &mut pace).await.ok() } else { None };
                let fell_back = ask.source.is_some_and(|wanted| wanted != source);
                return Ok(Found { city, forecast, source, fell_back, aqi });
            }
            Err(failure) => failures.push(failure_of(source.text_key(), failure)),
        }
    }
    Err(Problem::Sources(failures))
}
