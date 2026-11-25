use super::*;

/// A real-shaped geocoding answer (trimmed).
const SEARCH: &str = r#"{"results":[{"id":5913490,"name":"Calgary","latitude":51.05011,"longitude":-114.08529,"elevation":1045.0,"country_code":"CA","admin1":"Alberta","country":"Canada"},{"id":1,"name":"Calgary","latitude":56.6,"longitude":-6.1,"country":"United Kingdom","admin1":"Scotland"}],"generationtime_ms":0.6}"#;

/// A real-shaped forecast answer (trimmed to three days).
const FORECAST: &str = r#"{"latitude":51.05,"longitude":-114.08,"timezone":"America/Edmonton",
"current_units":{"temperature_2m":"°C"},
"current":{"time":"2026-11-05T10:15","interval":900,"temperature_2m":-3.4,"apparent_temperature":-8.9,"relative_humidity_2m":71,"wind_speed_10m":14.2,"weather_code":71,"is_day":1},
"daily":{"time":["2026-11-05","2026-11-06","2026-11-07"],"weather_code":[71,3,0],"temperature_2m_max":[-1.2,2.5,6.0],"temperature_2m_min":[-7.8,-5.1,-2.0],"precipitation_probability_max":[80,20,null]}}"#;

#[test]
fn search_finds_places() {
    let p = places(SEARCH).unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].label(), "Calgary, Alberta, Canada");
    assert!((p[0].lat - 51.05011).abs() < 1e-9);
    assert_eq!(p[1].label(), "Calgary, Scotland, United Kingdom");
    assert!(places(r#"{"generationtime_ms":0.2}"#).unwrap().is_empty());
}

#[test]
fn forecast_reads_now_and_days() {
    let f = forecast(FORECAST).unwrap();
    assert_eq!(degrees(f.temp), -3);
    assert_eq!(degrees(f.feels), -9);
    assert_eq!(f.humidity, 71);
    assert_eq!(f.code, 71);
    assert!(f.is_day);
    assert_eq!(f.days.len(), 3);
    assert_eq!(f.days[0].rain, 80);
    assert_eq!(f.days[2].rain, 0, "null chance reads as 0");
    assert_eq!(describe(f.days[1].code), "Cloudy");
}

#[test]
fn service_errors_are_reported() {
    let e = forecast(r#"{"error":true,"reason":"Latitude must be in range of -90 to 90°."}"#);
    assert_eq!(
        e,
        Err(Error::Service(
            "Latitude must be in range of -90 to 90°.".into()
        ))
    );
    assert_eq!(forecast("<html>"), Err(Error::Json));
}

#[test]
fn saved_round_trips() {
    let s = Saved {
        place: places(SEARCH).unwrap().remove(0),
        fetched: 1_793_900_000,
        forecast: Some(forecast(FORECAST).unwrap()),
    };
    assert_eq!(Saved::parse(&s.to_text()), Some(s));
    assert_eq!(Saved::parse("fetched=1\n"), None);
}

#[test]
fn paths_are_encoded() {
    assert_eq!(
        search_path(" São Paulo "),
        "/v1/search?name=S%C3%A3o%20Paulo&count=6&language=en&format=json"
    );
    let f = forecast_path(51.05011, -114.08529);
    assert!(f.starts_with("/v1/forecast?latitude=51.0501&longitude=-114.0853&current="));
    assert!(f.ends_with("&timezone=auto&forecast_days=7"));
}

#[test]
fn weekdays() {
    assert_eq!(weekday("2026-11-05"), Some(3)); // Thursday
    assert_eq!(weekday("2000-01-01"), Some(5)); // Saturday
    assert_eq!(weekday("nope"), None);
}

#[test]
fn json_is_strict_and_bounded() {
    assert_eq!(
        json::parse(r#"{"a":[1,2,{"b":"\u00e9\n"}]}"#).map(|v| v.get("a").is_some()),
        Ok(true)
    );
    assert!(json::parse("{\"a\":1,}").is_err());
    assert!(json::parse("[1] x").is_err());
    let deep = "[".repeat(100) + &"]".repeat(100);
    assert!(json::parse(&deep).is_err());
    assert_eq!(
        json::parse(r#""\ud83d\ude00""#),
        Ok(json::Value::String("😀".into()))
    );
}
