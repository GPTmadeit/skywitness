//! Hourly weather history from Open-Meteo (free, no key): ERA5/ECMWF reanalysis for the past,
//! the forecast archive for the last few days. Also place-name lookup and time zone lookup.
//!
//! Reanalysis is a ~10–25 km grid model, not a station log. Treat it as "what the weather
//! was like around there", which is why every weather check scores softly.

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

const VARS: &str = "temperature_2m,precipitation,snowfall,snow_depth,cloud_cover,weather_code,wind_speed_10m,wind_direction_10m,sunshine_duration";
/// Reanalysis lags real time by about five days; newer days come from the forecast service.
const ARCHIVE_LAG_DAYS: i64 = 6;

/// One hour of weather. Instant values are at the top of the hour; `precip`, `snowfall` and
/// `sunshine` are totals over the hour *ending* at that time, as Open-Meteo reports them.
#[derive(Clone, Debug, Default)]
pub struct Hour {
    pub temp: Option<f64>,
    pub precip: Option<f64>,
    pub snowfall: Option<f64>,
    pub snow_depth: Option<f64>,
    pub cloud: Option<f64>,
    pub code: Option<f64>,
    pub wind_speed: Option<f64>,
    pub wind_dir: Option<f64>,
    pub sunshine: Option<f64>,
}

/// What the checks see for one moment.
#[derive(Clone, Debug, Default)]
pub struct Wx {
    pub temp: Option<f64>,
    pub cloud: Option<f64>,
    pub code: Option<f64>,
    pub wind_speed: Option<f64>,
    pub wind_dir: Option<f64>,
    /// Precipitation in the hour containing the moment, mm.
    pub precip_now: Option<f64>,
    pub snowfall_now: Option<f64>,
    /// Precipitation over the previous 6 and 24 hours, mm.
    pub precip_6h: Option<f64>,
    pub precip_24h: Option<f64>,
    pub snow_depth: Option<f64>,
    /// Seconds of sunshine in the hour containing the moment.
    pub sunshine: Option<f64>,
}

pub struct History {
    hours: BTreeMap<i64, Hour>,
    pub sources: Vec<String>,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    #[serde(flatten)]
    vars: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct Response {
    hourly: Hourly,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .user_agent(concat!("skywitness/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("skywitness"))
}

fn cache_key(url: &str) -> String {
    use sha2::{Digest, Sha256};
    crate::update::hex(&Sha256::digest(url.as_bytes()))[..32].to_string()
}

pub fn get_json(url: &str, cacheable: bool) -> Result<serde_json::Value> {
    let path = if cacheable { cache_dir().map(|d| d.join(cache_key(url))) } else { None };
    if let Some(p) = &path
        && let Ok(text) = std::fs::read_to_string(p)
        && let Ok(v) = serde_json::from_str(&text)
    {
        return Ok(v);
    }
    let mut resp = agent().get(url).call().map_err(|e| anyhow::anyhow!("{e}")).with_context(|| format!("fetching {}", url.split('?').next().unwrap_or(url)))?;
    let text = resp.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string()?;
    let v: serde_json::Value = serde_json::from_str(&text).context("weather service sent something that isn't JSON")?;
    if v.get("error").and_then(|e| e.as_bool()) == Some(true) {
        bail!("weather service: {}", v.get("reason").and_then(|r| r.as_str()).unwrap_or("unknown error"));
    }
    if let Some(p) = &path {
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let _ = std::fs::write(p, &text);
    }
    Ok(v)
}

fn parse_into(v: serde_json::Value, hours: &mut BTreeMap<i64, Hour>) -> Result<usize> {
    let r: Response = serde_json::from_value(v).context("unexpected weather response")?;
    let col = |name: &str| -> Vec<Option<f64>> {
        r.hourly.vars.get(name).and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_f64()).collect()).unwrap_or_default()
    };
    let (temp, precip, snowfall, depth, cloud, code, ws, wd, sun) =
        (col("temperature_2m"), col("precipitation"), col("snowfall"), col("snow_depth"), col("cloud_cover"), col("weather_code"), col("wind_speed_10m"), col("wind_direction_10m"), col("sunshine_duration"));
    let g = |c: &Vec<Option<f64>>, i: usize| c.get(i).copied().flatten();
    let mut n = 0;
    for (i, t) in r.hourly.time.iter().enumerate() {
        let Ok(nt) = NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M") else { continue };
        let h = Hour {
            temp: g(&temp, i),
            precip: g(&precip, i),
            snowfall: g(&snowfall, i),
            snow_depth: g(&depth, i),
            cloud: g(&cloud, i),
            code: g(&code, i),
            wind_speed: g(&ws, i),
            wind_dir: g(&wd, i),
            sunshine: g(&sun, i),
        };
        // Forecast-service rows for days not yet happened are all null; skip them.
        if h.temp.is_none() && h.cloud.is_none() && h.precip.is_none() {
            continue;
        }
        hours.insert(nt.and_utc().timestamp(), h);
        n += 1;
    }
    Ok(n)
}

impl History {
    /// Downloads every hour from a day before `from` (so "rained in the last 24 h" works at the
    /// start of the window) to the end of `to`.
    pub fn fetch(lat: f64, lon: f64, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Self> {
        let start = (from - Duration::days(1)).date_naive();
        let end = (to + Duration::hours(1)).date_naive();
        let today = Utc::now().date_naive();
        let split = today - Duration::days(ARCHIVE_LAG_DAYS);
        let mut hours = BTreeMap::new();
        let mut sources = Vec::new();
        let q = |s: NaiveDate, e: NaiveDate| {
            format!("latitude={lat:.4}&longitude={lon:.4}&start_date={s}&end_date={e}&hourly={VARS}&timezone=GMT&wind_speed_unit=ms")
        };
        if start < split {
            let e = end.min(split - Duration::days(1));
            let n = parse_into(get_json(&format!("https://archive-api.open-meteo.com/v1/archive?{}", q(start, e)), true)?, &mut hours)?;
            sources.push(format!("Open-Meteo historical archive (ERA5 reanalysis) {start}…{e}: {n} h"));
        }
        if end >= split {
            let s = start.max(split);
            let e = end.min(today + Duration::days(1));
            if s <= e {
                let n = parse_into(get_json(&format!("https://api.open-meteo.com/v1/forecast?{}", q(s, e)), false)?, &mut hours)?;
                sources.push(format!("Open-Meteo recent model analysis {s}…{e}: {n} h"));
            }
        }
        Ok(History { hours, sources })
    }

    pub fn is_empty(&self) -> bool {
        self.hours.is_empty()
    }

    fn hour(&self, ts: i64) -> Option<&Hour> {
        self.hours.get(&ts)
    }

    /// Weather as seen at instant `t`.
    pub fn at(&self, t: DateTime<Utc>) -> Option<Wx> {
        let floor = t.with_minute(0)?.with_second(0)?.with_nanosecond(0)?.timestamp();
        let exact = t.timestamp() == floor;
        // The hour containing t ends at the next top of the hour (or at t itself if t is on it).
        let bucket = if exact { floor } else { floor + 3600 };
        let a = self.hour(floor);
        let b = self.hour(floor + 3600);
        if a.is_none() && b.is_none() {
            return None;
        }
        let frac = (t.timestamp() - floor) as f64 / 3600.0;
        let lerp = |f: fn(&Hour) -> Option<f64>| match (a.and_then(f), b.and_then(f)) {
            (Some(x), Some(y)) => Some(x + (y - x) * frac),
            (x, y) => if frac < 0.5 { x.or(y) } else { y.or(x) },
        };
        let nearest = |f: fn(&Hour) -> Option<f64>| if frac < 0.5 { a.and_then(f).or(b.and_then(f)) } else { b.and_then(f).or(a.and_then(f)) };
        let wind_dir = match (a.and_then(|h| h.wind_dir), b.and_then(|h| h.wind_dir)) {
            (Some(x), Some(y)) => {
                let d = (y - x + 540.0).rem_euclid(360.0) - 180.0;
                Some((x + d * frac).rem_euclid(360.0))
            }
            (x, y) => x.or(y),
        };
        let sum_back = |hours: i64| -> Option<f64> {
            let mut total = 0.0;
            let mut seen = false;
            for k in 0..hours {
                if let Some(p) = self.hour(bucket - k * 3600).and_then(|h| h.precip) {
                    total += p;
                    seen = true;
                }
            }
            seen.then_some(total)
        };
        let now = self.hour(bucket);
        Some(Wx {
            temp: lerp(|h| h.temp),
            cloud: lerp(|h| h.cloud),
            code: nearest(|h| h.code),
            wind_speed: lerp(|h| h.wind_speed),
            wind_dir,
            precip_now: now.and_then(|h| h.precip),
            snowfall_now: now.and_then(|h| h.snowfall),
            precip_6h: sum_back(6),
            precip_24h: sum_back(24),
            snow_depth: nearest(|h| h.snow_depth),
            sunshine: now.and_then(|h| h.sunshine),
        })
    }
}

pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub tz: Option<String>,
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub fn geocode(name: &str) -> Result<Place> {
    let v = get_json(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&format=json", enc(name)), false)?;
    let r = v.get("results").and_then(|r| r.get(0)).with_context(|| format!("no place called {name:?} found; try --at LAT,LON"))?;
    let s = |k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let label = [s("name"), s("admin1"), s("country")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    Ok(Place {
        name: label,
        lat: r.get("latitude").and_then(|x| x.as_f64()).context("no latitude")?,
        lon: r.get("longitude").and_then(|x| x.as_f64()).context("no longitude")?,
        tz: r.get("timezone").and_then(|x| x.as_str()).map(String::from),
    })
}

/// IANA time zone name for a coordinate, via the forecast service.
pub fn timezone_of(lat: f64, lon: f64) -> Result<String> {
    let v = get_json(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&timezone=auto&forecast_days=1&current=is_day"), false)?;
    v.get("timezone").and_then(|t| t.as_str()).map(String::from).context("no time zone in response")
}

/// Build a history straight from rows (tests and the offline demo).
#[cfg(test)]
pub fn from_rows(rows: Vec<(DateTime<Utc>, Hour)>) -> History {
    History { hours: rows.into_iter().map(|(t, h)| (t.timestamp(), h)).collect(), sources: vec!["test".into()] }
}

#[allow(dead_code)]
pub fn utc(y: i32, m: u32, d: u32, h: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_instants_and_reads_hour_totals_from_the_right_bucket() {
        let mk = |cloud, precip, dir| Hour { cloud: Some(cloud), precip: Some(precip), wind_dir: Some(dir), ..Default::default() };
        let h = from_rows(vec![(utc(2025, 1, 1, 10), mk(0.0, 0.0, 350.0)), (utc(2025, 1, 1, 11), mk(100.0, 2.0, 10.0)), (utc(2025, 1, 1, 12), mk(100.0, 0.0, 10.0))]);
        let w = h.at(utc(2025, 1, 1, 10) + Duration::minutes(15)).unwrap();
        assert!((w.cloud.unwrap() - 25.0).abs() < 1e-9);
        // 10:15 is inside the hour 10:00–11:00, which Open-Meteo labels 11:00.
        assert_eq!(w.precip_now, Some(2.0));
        // Wind direction interpolates across north, not through south.
        let d = w.wind_dir.unwrap();
        assert!(d > 350.0 || d < 1.0, "{d}");
        assert_eq!(h.at(utc(2025, 1, 1, 12)).unwrap().precip_now, Some(0.0));
        assert_eq!(h.at(utc(2025, 1, 1, 12)).unwrap().precip_6h, Some(2.0));
        assert!(h.at(utc(2025, 1, 2, 12)).is_none());
    }

    #[test]
    fn url_encoding_keeps_names_safe() {
        assert_eq!(enc("São Paulo&x=1"), "S%C3%A3o%20Paulo%26x%3D1");
    }
}
