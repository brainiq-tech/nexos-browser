//! nexos-weather: the Weather app's engine (no network code here).
//!
//! - [`search_path`] and [`forecast_path`]: the Open-Meteo request paths
//!   (`geocoding-api.open-meteo.com` and `api.open-meteo.com`, free, no key).
//! - [`json`]: a small, strict JSON parser (depth and size limited).
//! - [`places`] and [`forecast`]: the parts of the answers NexOS shows.
//! - [`Saved`]: the forecast the app keeps, which the desktop widget reads.
//! - [`describe`]: words for the WMO weather codes Open-Meteo uses.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod json;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use json::Value;

/// The geocoding host.
pub const GEO_HOST: &str = "geocoding-api.open-meteo.com";
/// The forecast host.
pub const API_HOST: &str = "api.open-meteo.com";
/// Days of forecast asked for.
pub const DAYS: usize = 7;

/// A place found by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub name: String,
    /// State or province (may be empty).
    pub region: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

impl Place {
    /// "Calgary, Alberta, Canada".
    pub fn label(&self) -> String {
        let mut s = self.name.clone();
        for part in [&self.region, &self.country] {
            if !part.is_empty() && *part != self.name {
                s.push_str(", ");
                s.push_str(part);
            }
        }
        s
    }
}

/// One day of the forecast.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// "2026-11-05".
    pub date: String,
    pub code: u32,
    pub max: f64,
    pub min: f64,
    /// Chance of rain or snow, percent.
    pub rain: u32,
}

/// The weather now and the days ahead.
#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    /// °C.
    pub temp: f64,
    pub feels: f64,
    /// Percent.
    pub humidity: u32,
    /// km/h.
    pub wind: f64,
    pub code: u32,
    pub is_day: bool,
    /// The place's local time of the reading ("2026-11-05T10:15").
    pub time: String,
    pub days: Vec<Day>,
}

/// Percent-encodes a query value.
fn encode(v: &str) -> String {
    let mut out = String::new();
    for b in v.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(b));
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The path to look a place up by name (on [`GEO_HOST`]).
pub fn search_path(name: &str) -> String {
    let name: String = name.trim().chars().take(80).collect();
    format!(
        "/v1/search?name={}&count=6&language=en&format=json",
        encode(&name)
    )
}

/// The path for the forecast at (lat, lon) (on [`API_HOST`]).
pub fn forecast_path(lat: f64, lon: f64) -> String {
    format!(
        "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &timezone=auto&forecast_days={DAYS}"
    )
}

/// Why an answer couldn't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not JSON, or too deep or large.
    Json,
    /// JSON, but not the shape Open-Meteo sends.
    Shape(&'static str),
    /// Open-Meteo said why (its "reason" field).
    Service(String),
}

fn service_error(v: &Value) -> Option<Error> {
    (v.get("error").and_then(Value::as_bool) == Some(true)).then(|| {
        Error::Service(String::from(
            v.get("reason")
                .and_then(Value::as_str)
                .unwrap_or("unknown error"),
        ))
    })
}

/// The places in a geocoding answer (none found: empty).
pub fn places(body: &str) -> Result<Vec<Place>, Error> {
    let v = json::parse(body).map_err(|_| Error::Json)?;
    if let Some(e) = service_error(&v) {
        return Err(e);
    }
    let Some(list) = v.get("results").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for r in list {
        let (Some(name), Some(lat), Some(lon)) = (
            r.get("name").and_then(Value::as_str),
            r.get("latitude").and_then(Value::as_f64),
            r.get("longitude").and_then(Value::as_f64),
        ) else {
            continue;
        };
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            continue;
        }
        out.push(Place {
            name: String::from(name),
            region: String::from(r.get("admin1").and_then(Value::as_str).unwrap_or("")),
            country: String::from(r.get("country").and_then(Value::as_str).unwrap_or("")),
            lat,
            lon,
        });
    }
    Ok(out)
}

/// The forecast answer.
pub fn forecast(body: &str) -> Result<Forecast, Error> {
    let v = json::parse(body).map_err(|_| Error::Json)?;
    if let Some(e) = service_error(&v) {
        return Err(e);
    }
    let cur = v.get("current").ok_or(Error::Shape("no current weather"))?;
    let num = |o: &Value, k: &'static str| o.get(k).and_then(Value::as_f64).ok_or(Error::Shape(k));
    let daily = v.get("daily").ok_or(Error::Shape("no daily forecast"))?;
    let col = |k: &'static str| {
        daily
            .get(k)
            .and_then(Value::as_array)
            .ok_or(Error::Shape(k))
    };
    let dates = col("time")?;
    let codes = col("weather_code")?;
    let maxs = col("temperature_2m_max")?;
    let mins = col("temperature_2m_min")?;
    let rain = daily
        .get("precipitation_probability_max")
        .and_then(Value::as_array);
    let mut days = Vec::new();
    for (i, date) in dates.iter().take(DAYS).enumerate() {
        let (Some(date), Some(code), Some(max), Some(min)) = (
            date.as_str(),
            codes.get(i).and_then(Value::as_f64),
            maxs.get(i).and_then(Value::as_f64),
            mins.get(i).and_then(Value::as_f64),
        ) else {
            continue;
        };
        days.push(Day {
            date: String::from(date),
            code: code as u32,
            max,
            min,
            rain: rain
                .and_then(|r| r.get(i))
                .and_then(Value::as_f64)
                .map_or(0, |p| p.clamp(0.0, 100.0) as u32),
        });
    }
    Ok(Forecast {
        temp: num(cur, "temperature_2m")?,
        feels: num(cur, "apparent_temperature")?,
        humidity: num(cur, "relative_humidity_2m")?.clamp(0.0, 100.0) as u32,
        wind: num(cur, "wind_speed_10m")?,
        code: num(cur, "weather_code")? as u32,
        is_day: cur.get("is_day").and_then(Value::as_f64) != Some(0.0),
        time: String::from(cur.get("time").and_then(Value::as_str).unwrap_or("")),
        days,
    })
}

/// Words for a WMO weather code.
pub fn describe(code: u32) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51..=55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61..=65 => "Rain",
        66 | 67 => "Freezing rain",
        71..=75 => "Snow",
        77 => "Snow grains",
        80..=82 => "Showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorm",
        96..=99 => "Thunderstorm with hail",
        _ => "Unknown",
    }
}

/// Day of the week for "YYYY-MM-DD" (0 = Monday).
pub fn weekday(date: &str) -> Option<usize> {
    let mut p = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    // 1970-01-01 was a Thursday (3).
    Some((days + 3).rem_euclid(7) as usize)
}

/// What the app saves (in its own storage) and the desktop widget reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub place: Place,
    /// When it was fetched (Unix seconds, from the clock service; 0 unknown).
    pub fetched: u64,
    pub forecast: Option<Forecast>,
}

impl Saved {
    /// Line-based text: `key=value`, days as `day=date|code|max|min|rain`.
    pub fn to_text(&self) -> String {
        let p = &self.place;
        let clean = |s: &str| s.replace(['\n', '|', '='], " ");
        let mut t = format!(
            "place={}|{}|{}|{}|{}\nfetched={}\n",
            clean(&p.name),
            clean(&p.region),
            clean(&p.country),
            p.lat,
            p.lon,
            self.fetched
        );
        if let Some(f) = &self.forecast {
            t.push_str(&format!(
                "now={}|{}|{}|{}|{}|{}|{}\n",
                f.temp,
                f.feels,
                f.humidity,
                f.wind,
                f.code,
                u8::from(f.is_day),
                clean(&f.time)
            ));
            for d in &f.days {
                t.push_str(&format!(
                    "day={}|{}|{}|{}|{}\n",
                    clean(&d.date),
                    d.code,
                    d.max,
                    d.min,
                    d.rain
                ));
            }
        }
        t
    }

    /// Reads [`Saved::to_text`] (None if there's no place).
    pub fn parse(text: &str) -> Option<Saved> {
        let mut place = None;
        let mut fetched = 0;
        let mut now: Option<Forecast> = None;
        let mut days = Vec::new();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let f: Vec<&str> = v.split('|').collect();
            match (k, f.len()) {
                ("place", 5) => {
                    place = Some(Place {
                        name: String::from(f[0]),
                        region: String::from(f[1]),
                        country: String::from(f[2]),
                        lat: f[3].parse().ok()?,
                        lon: f[4].parse().ok()?,
                    });
                }
                ("fetched", 1) => fetched = f[0].parse().unwrap_or(0),
                ("now", 7) => {
                    now = Some(Forecast {
                        temp: f[0].parse().ok()?,
                        feels: f[1].parse().ok()?,
                        humidity: f[2].parse().ok()?,
                        wind: f[3].parse().ok()?,
                        code: f[4].parse().ok()?,
                        is_day: f[5] == "1",
                        time: String::from(f[6]),
                        days: Vec::new(),
                    });
                }
                ("day", 5) if days.len() < DAYS => days.push(Day {
                    date: String::from(f[0]),
                    code: f[1].parse().ok()?,
                    max: f[2].parse().ok()?,
                    min: f[3].parse().ok()?,
                    rain: f[4].parse().ok()?,
                }),
                _ => {}
            }
        }
        let forecast = now.map(|mut n| {
            n.days = days;
            n
        });
        Some(Saved {
            place: place?,
            fetched,
            forecast,
        })
    }
}

/// Rounds to a whole degree for display ("-3", "12").
pub fn degrees(v: f64) -> i32 {
    let r = if v < 0.0 { v - 0.5 } else { v + 0.5 };
    r as i32
}

#[cfg(test)]
mod tests;
