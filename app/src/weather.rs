//! The start page's weather: Open-Meteo (free, no account, no key), through
//! the NexOS weather engine. Only fetched once you name your city; only the
//! city's coordinates are sent.

use std::sync::mpsc::{Receiver, Sender, channel};

/// A place: name and coordinates.
#[derive(Debug, Clone)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// What a fetch found.
#[derive(Debug)]
pub enum Found {
    Place(Place),
    /// The line the start page shows.
    Line(String),
    Error(String),
}

fn get(host: &str, path: &str) -> Result<String, String> {
    let url = format!("https://{host}{path}");
    let resp = crate::netlog::get(&url)
        .header("User-Agent", "NexOS-Browser/0.1")
        .call();
    crate::netlog::own(&url, "Weather", resp.is_ok());
    let mut resp = resp.map_err(|e| format!("Weather unavailable ({e})"))?;
    resp.body_mut()
        .with_config()
        .limit(1 << 20)
        .read_to_string()
        .map_err(|e| format!("Weather unavailable ({e})"))
}

fn forecast(p: &Place) -> Result<String, String> {
    let body = get(
        nexos_weather::API_HOST,
        &nexos_weather::forecast_path(p.lat, p.lon),
    )?;
    let f = nexos_weather::forecast(&body)
        .map_err(|_| String::from("Weather unavailable (unexpected answer)"))?;
    Ok(format!(
        "{}° {} · {}",
        nexos_weather::degrees(f.temp),
        nexos_weather::describe(f.code),
        p.name
    ))
}

/// Starts a fetch in the background: a city to look up, or a known place.
pub fn start(city: Option<String>, place: Option<Place>) -> Receiver<Found> {
    let (tx, rx): (Sender<Found>, Receiver<Found>) = channel();
    std::thread::spawn(move || {
        let place = match (place, city) {
            (Some(p), _) => p,
            (None, Some(c)) => {
                let found =
                    get(nexos_weather::GEO_HOST, &nexos_weather::search_path(&c)).and_then(|b| {
                        nexos_weather::places(&b)
                            .map_err(|_| String::from("Weather unavailable (unexpected answer)"))
                    });
                match found {
                    Ok(v) if !v.is_empty() => {
                        let p = Place {
                            name: v[0].name.clone(),
                            lat: v[0].lat,
                            lon: v[0].lon,
                        };
                        let _ = tx.send(Found::Place(p.clone()));
                        p
                    }
                    Ok(_) => {
                        let _ = tx.send(Found::Error(format!("No place called {c} was found")));
                        return;
                    }
                    Err(e) => {
                        let _ = tx.send(Found::Error(e));
                        return;
                    }
                }
            }
            (None, None) => return,
        };
        let _ = tx.send(match forecast(&place) {
            Ok(l) => Found::Line(l),
            Err(e) => Found::Error(e),
        });
    });
    rx
}
